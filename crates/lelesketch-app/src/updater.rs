//! GitHub Releases auto-updater for `lelesketch`.

use std::fs;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::thread;

use serde::Deserialize;

pub(crate) const REPO_URL: &str = "https://github.com/leleplumi/lelesketch";
const LATEST_RELEASE_API: &str =
    "https://api.github.com/repos/leleplumi/lelesketch/releases/latest";
const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone, Default)]
pub(crate) enum UpdateStatus {
    #[default]
    Idle,
    Checking,
    UpToDate {
        version: String,
    },
    Available {
        tag: String,
        notes: String,
        html_url: String,
        asset_url: Option<String>,
        asset_name: Option<String>,
    },
    Downloading {
        tag: String,
    },
    ReadyToRestart {
        tag: String,
        staged_exe: PathBuf,
    },
    Error(String),
}

#[derive(Deserialize)]
struct ReleasePayload {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    assets: Vec<ReleaseAsset>,
}

#[derive(Deserialize)]
struct ReleaseAsset {
    name: String,
    browser_download_url: String,
}

pub(crate) struct AppUpdater {
    pub(crate) status: Arc<Mutex<UpdateStatus>>,
}

impl AppUpdater {
    #[must_use]
    pub(crate) fn new() -> Self {
        cleanup_old_binary();
        let updater = Self {
            status: Arc::new(Mutex::new(UpdateStatus::Idle)),
        };
        updater.check_in_background(true);
        updater
    }

    pub(crate) fn snapshot(&self) -> UpdateStatus {
        self.status
            .lock()
            .map(|g| g.clone())
            .unwrap_or(UpdateStatus::Idle)
    }

    pub(crate) fn check_in_background(&self, quiet_errors: bool) {
        if let Ok(mut g) = self.status.lock() {
            if matches!(
                *g,
                UpdateStatus::Checking | UpdateStatus::Downloading { .. }
            ) {
                return;
            }
            if !quiet_errors {
                *g = UpdateStatus::Checking;
            }
        }
        let state = Arc::clone(&self.status);
        let _ = thread::Builder::new()
            .name("updater-check".to_owned())
            .spawn(move || {
                let result = fetch_latest_release();
                if let Ok(mut g) = state.lock() {
                    match result {
                        Ok(Some(avail)) => *g = avail,
                        Ok(None) => {
                            if !quiet_errors {
                                *g = UpdateStatus::UpToDate {
                                    version: CURRENT_VERSION.to_owned(),
                                };
                            }
                        }
                        Err(err) => {
                            if !quiet_errors {
                                *g = UpdateStatus::Error(err);
                            }
                        }
                    }
                }
            });
    }

    pub(crate) fn download_update(&self, tag: String, asset_url: String, asset_name: String) {
        if let Ok(mut g) = self.status.lock() {
            if matches!(*g, UpdateStatus::Downloading { .. }) {
                return;
            }
            *g = UpdateStatus::Downloading { tag: tag.clone() };
        }
        let state = Arc::clone(&self.status);
        let _ = thread::Builder::new()
            .name("updater-download".to_owned())
            .spawn(move || {
                let res = download_and_stage_exe(&asset_url, &asset_name);
                if let Ok(mut g) = state.lock() {
                    *g = match res {
                        Ok(staged_exe) => UpdateStatus::ReadyToRestart { tag, staged_exe },
                        Err(err) => UpdateStatus::Error(err),
                    };
                }
            });
    }
}

fn fetch_latest_release() -> Result<Option<UpdateStatus>, String> {
    let ua = format!("lelesketch/{CURRENT_VERSION}");
    let mut resp = ureq::get(LATEST_RELEASE_API)
        .header("User-Agent", &ua)
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| format!("Update check failed: {e}"))?;

    let body = resp
        .body_mut()
        .read_to_string()
        .map_err(|e| format!("Failed to read release response: {e}"))?;
    let payload: ReleasePayload =
        serde_json::from_str(&body).map_err(|e| format!("Invalid GitHub release JSON: {e}"))?;

    if !is_newer_version(&payload.tag_name, CURRENT_VERSION) {
        return Ok(None);
    }

    let picked = pick_platform_asset(&payload.assets);
    Ok(Some(UpdateStatus::Available {
        tag: payload.tag_name,
        notes: payload.body,
        html_url: payload.html_url,
        asset_url: picked.map(|a| a.browser_download_url.clone()),
        asset_name: picked.map(|a| a.name.clone()),
    }))
}

fn is_installer_asset(lower: &str) -> bool {
    lower.contains("setup") || lower.contains("installer")
}

fn pick_platform_asset(assets: &[ReleaseAsset]) -> Option<&ReleaseAsset> {
    if cfg!(target_os = "windows") {
        assets
            .iter()
            .find(|a| {
                let lower = a.name.to_lowercase();
                lower.ends_with(".exe") && !is_installer_asset(&lower)
            })
            .or_else(|| {
                assets.iter().find(|a| {
                    let lower = a.name.to_lowercase();
                    lower.ends_with(".zip")
                        && (lower.contains("win") || lower.contains("lelesketch"))
                        && !is_installer_asset(&lower)
                })
            })
    } else if cfg!(target_os = "linux") {
        assets.iter().find(|a| {
            let lower = a.name.to_lowercase();
            lower.ends_with(".zip") && lower.contains("linux") && !is_installer_asset(&lower)
        })
    } else {
        None
    }
}

fn download_and_stage_exe(url: &str, asset_name: &str) -> Result<PathBuf, String> {
    let ua = format!("lelesketch/{CURRENT_VERSION}");
    let mut resp = ureq::get(url)
        .header("User-Agent", &ua)
        .call()
        .map_err(|e| format!("Download failed: {e}"))?;
    let bytes = resp
        .body_mut()
        .with_config()
        .limit(128 * 1024 * 1024)
        .read_to_vec()
        .map_err(|e| format!("Failed reading update payload: {e}"))?;

    let staged_name = if cfg!(target_os = "windows") {
        "lelesketch_update_staging.exe"
    } else {
        "lelesketch_update_staging"
    };
    let staged_path = std::env::temp_dir().join(staged_name);
    if asset_name.to_lowercase().ends_with(".zip") {
        let mut archive = zip::ZipArchive::new(Cursor::new(bytes))
            .map_err(|e| format!("Invalid update zip archive: {e}"))?;
        let mut found = None;
        for idx in 0..archive.len() {
            let mut file = archive
                .by_index(idx)
                .map_err(|e| format!("Zip entry error: {e}"))?;
            let fname = file.name().to_lowercase();
            let is_target_bin = if cfg!(target_os = "windows") {
                fname.ends_with(".exe") && !is_installer_asset(&fname)
            } else {
                !file.is_dir() && (fname == "lelesketch" || fname.ends_with("/lelesketch"))
            };
            if is_target_bin {
                let mut buf = Vec::new();
                file.read_to_end(&mut buf)
                    .map_err(|e| format!("Failed extracting binary: {e}"))?;
                found = Some(buf);
                break;
            }
        }
        let bin_bytes =
            found.ok_or_else(|| "No application binary found inside zip asset".to_owned())?;
        fs::write(&staged_path, bin_bytes)
            .map_err(|e| format!("Failed writing staged binary: {e}"))?;
    } else {
        fs::write(&staged_path, bytes).map_err(|e| format!("Failed writing staged binary: {e}"))?;
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(meta) = fs::metadata(&staged_path) {
            let mut perms = meta.permissions();
            perms.set_mode(0o755);
            let _ = fs::set_permissions(&staged_path, perms);
        }
    }

    Ok(staged_path)
}

/// Replaces the current running binary cleanly via Windows rename-while-running and restarts.
pub(crate) fn apply_staged_update_and_restart(staged_exe: &Path) -> Result<(), String> {
    let current_exe =
        std::env::current_exe().map_err(|e| format!("Cannot locate current exe: {e}"))?;
    let old_exe = old_backup_path(&current_exe);
    let _ = fs::remove_file(&old_exe);
    fs::rename(&current_exe, &old_exe)
        .map_err(|e| format!("Failed to stage existing executable: {e}"))?;

    if let Err(err) = fs::copy(staged_exe, &current_exe) {
        let _ = fs::rename(&old_exe, &current_exe);
        return Err(format!("Failed to install new executable: {err}"));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(meta) = fs::metadata(&current_exe) {
            let mut perms = meta.permissions();
            perms.set_mode(0o755);
            let _ = fs::set_permissions(&current_exe, perms);
        }
    }
    let _ = fs::remove_file(staged_exe);

    Command::new(&current_exe)
        .spawn()
        .map_err(|e| format!("Updated binary saved, but restart failed: {e}"))?;
    Ok(())
}

fn old_backup_path(current_exe: &Path) -> PathBuf {
    let mut os = current_exe.as_os_str().to_os_string();
    os.push(".old");
    PathBuf::from(os)
}

fn cleanup_old_binary() {
    if let Ok(current_exe) = std::env::current_exe() {
        let old = old_backup_path(&current_exe);
        if old.exists() {
            let _ = fs::remove_file(old);
        }
    }
}

#[must_use]
pub(crate) fn is_newer_version(remote_tag: &str, current: &str) -> bool {
    let parse = |s: &str| -> (u32, u32, u32) {
        let clean = s
            .trim()
            .trim_start_matches(['v', 'V'])
            .split(['-', '+'])
            .next()
            .unwrap_or("");
        let mut parts = clean.split('.').map(|p| p.parse::<u32>().unwrap_or(0));
        (
            parts.next().unwrap_or(0),
            parts.next().unwrap_or(0),
            parts.next().unwrap_or(0),
        )
    };
    parse(remote_tag) > parse(current)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_tag_comparison_handles_v_prefix() {
        assert!(is_newer_version("v0.2.0", "0.1.0"));
        assert!(is_newer_version("0.1.1", "0.1.0"));
        assert!(!is_newer_version("v0.1.0", "0.1.0"));
        assert!(!is_newer_version("v0.0.9", "0.1.0"));
    }
}
