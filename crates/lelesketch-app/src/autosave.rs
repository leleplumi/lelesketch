//! Periodic background autosave and ungraceful-exit crash recovery.

use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use lelesketch_core::{Project, load_project_from_file, save_project_to_bytes};

const AUTOSAVE_INTERVAL: Duration = Duration::from_secs(45);
const RECOVERY_FILENAME: &str = "recovery.lele";
const TEMP_RECOVERY_FILENAME: &str = "recovery.lele.tmp";

/// Manages background crash-recovery `.lele` snapshots.
pub(crate) struct AutosaveManager {
    dir: Option<PathBuf>,
    last_save: Instant,
    interval: Duration,
    pub(crate) pending_recovery_path: Option<PathBuf>,
    pub(crate) recovery_prompt_open: bool,
}

impl AutosaveManager {
    #[must_use]
    pub(crate) fn new(app_data_dir: Option<PathBuf>) -> Self {
        let dir = app_data_dir.map(|d| d.join("autosave"));
        let pending = dir
            .as_ref()
            .map(|d| d.join(RECOVERY_FILENAME))
            .filter(|p| p.is_file());
        let recovery_prompt_open = pending.is_some();
        Self {
            dir,
            last_save: Instant::now(),
            interval: AUTOSAVE_INTERVAL,
            pending_recovery_path: pending,
            recovery_prompt_open,
        }
    }

    /// Writes an atomic recovery `.lele` file when `dirty` and the autosave interval elapsed.
    pub(crate) fn maybe_autosave(&mut self, project: &Project, dirty: bool) {
        if !dirty || self.recovery_prompt_open || self.last_save.elapsed() < self.interval {
            return;
        }
        self.write_snapshot(project);
        self.last_save = Instant::now();
    }

    pub(crate) fn write_snapshot(&self, project: &Project) {
        let Some(dir) = &self.dir else {
            return;
        };
        if fs::create_dir_all(dir).is_err() {
            return;
        }
        let Ok(bytes) = save_project_to_bytes(project) else {
            return;
        };
        let tmp = dir.join(TEMP_RECOVERY_FILENAME);
        let dst = dir.join(RECOVERY_FILENAME);
        if fs::write(&tmp, &bytes).is_ok() && fs::rename(&tmp, &dst).is_err() {
            let _ = fs::write(&dst, &bytes);
            let _ = fs::remove_file(&tmp);
        }
    }

    pub(crate) fn load_recovery(&mut self) -> Result<Project, String> {
        let Some(path) = self.pending_recovery_path.clone() else {
            return Err("No recovery file present".to_owned());
        };
        let res = load_project_from_file(&path);
        if res.is_ok() {
            self.recovery_prompt_open = false;
            self.pending_recovery_path = None;
        }
        res
    }

    pub(crate) fn clear_recovery(&mut self) {
        self.recovery_prompt_open = false;
        self.pending_recovery_path = None;
        let Some(dir) = &self.dir else {
            return;
        };
        let _ = fs::remove_file(dir.join(RECOVERY_FILENAME));
        let _ = fs::remove_file(dir.join(TEMP_RECOVERY_FILENAME));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn autosave_writes_detects_and_cleans_recovery() {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("lelesketch_autosave_test_{nonce}"));
        let mgr = AutosaveManager::new(Some(root.clone()));
        assert!(!mgr.recovery_prompt_open);

        let project = Project::new(32, 32);
        mgr.write_snapshot(&project);

        let mut recovered_mgr = AutosaveManager::new(Some(root.clone()));
        assert!(recovered_mgr.recovery_prompt_open);
        let loaded = recovered_mgr.load_recovery().unwrap();
        assert_eq!(loaded.width, 32);
        assert_eq!(loaded.height, 32);

        recovered_mgr.clear_recovery();
        let clean_mgr = AutosaveManager::new(Some(root.clone()));
        assert!(!clean_mgr.recovery_prompt_open);

        let _ = fs::remove_dir_all(root);
    }
}
