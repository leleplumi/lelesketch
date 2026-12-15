//! System and custom TrueType/OpenType font discovery and lazy loading for text layers.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use lelesketch_core::is_valid_font_bytes;

#[derive(Debug, Clone)]
pub(crate) struct FontEntry {
    pub(crate) name: String,
    path: Option<PathBuf>,
    bytes: Option<Vec<u8>>,
}

/// Discovers installed OS fonts lazily and serves cached font bytes by name.
pub(crate) struct FontCatalog {
    default_bytes: Vec<u8>,
    entries: Vec<FontEntry>,
}

impl FontCatalog {
    #[must_use]
    pub(crate) fn new(default_bytes: Vec<u8>) -> Self {
        let entries = discover_system_fonts();
        Self {
            default_bytes,
            entries,
        }
    }

    pub(crate) fn entries(&self) -> &[FontEntry] {
        &self.entries
    }

    /// Loads a `.ttf`/`.otf` file chosen by the user and returns its catalog name if valid.
    pub(crate) fn load_custom_font(&mut self, path: &Path) -> Option<String> {
        let bytes = fs::read(path).ok()?;
        if !is_valid_font_bytes(&bytes) {
            return None;
        }
        let name = path
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("Custom Font")
            .to_owned();
        if let Some(existing) = self
            .entries
            .iter_mut()
            .find(|e| e.name.eq_ignore_ascii_case(&name))
        {
            existing.path = Some(path.to_path_buf());
            existing.bytes = Some(bytes);
            return Some(existing.name.clone());
        }
        self.entries.push(FontEntry {
            name: name.clone(),
            path: Some(path.to_path_buf()),
            bytes: Some(bytes),
        });
        self.entries.sort_by(|a, b| a.name.cmp(&b.name));
        Some(name)
    }

    /// Returns cached font bytes for `font_name`, lazily reading from disk on first use.
    pub(crate) fn bytes_for(&mut self, font_name: &str) -> &[u8] {
        if font_name.is_empty() {
            return &self.default_bytes;
        }
        let Some(idx) = self
            .entries
            .iter()
            .position(|e| e.name.eq_ignore_ascii_case(font_name))
        else {
            return &self.default_bytes;
        };
        if self.entries[idx].bytes.is_none()
            && let Some(path) = &self.entries[idx].path
            && let Ok(raw) = fs::read(path)
            && is_valid_font_bytes(&raw)
        {
            self.entries[idx].bytes = Some(raw);
        }
        self.entries[idx]
            .bytes
            .as_deref()
            .unwrap_or(&self.default_bytes)
    }
}

fn discover_system_fonts() -> Vec<FontEntry> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    #[cfg(windows)]
    {
        if let Ok(windir) = std::env::var("WINDIR") {
            dirs.push(PathBuf::from(windir).join("Fonts"));
        } else {
            dirs.push(PathBuf::from(r"C:\Windows\Fonts"));
        }
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            dirs.push(PathBuf::from(local).join(r"Microsoft\Windows\Fonts"));
        }
    }
    #[cfg(target_os = "linux")]
    {
        dirs.push(PathBuf::from("/usr/share/fonts"));
        dirs.push(PathBuf::from("/usr/local/share/fonts"));
        if let Ok(home) = std::env::var("HOME") {
            dirs.push(PathBuf::from(&home).join(".local/share/fonts"));
            dirs.push(PathBuf::from(home).join(".fonts"));
        }
    }
    #[cfg(target_os = "macos")]
    {
        dirs.push(PathBuf::from("/System/Library/Fonts"));
        dirs.push(PathBuf::from("/Library/Fonts"));
        if let Ok(home) = std::env::var("HOME") {
            dirs.push(PathBuf::from(home).join("Library/Fonts"));
        }
    }

    let mut map: BTreeMap<String, PathBuf> = BTreeMap::new();
    for dir in dirs {
        collect_font_files(&dir, 2, &mut map);
    }
    map.into_iter()
        .map(|(name, path)| FontEntry {
            name,
            path: Some(path),
            bytes: None,
        })
        .collect()
}

fn collect_font_files(dir: &Path, depth: u8, out: &mut BTreeMap<String, PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if depth > 0 {
                collect_font_files(&path, depth - 1, out);
            }
            continue;
        }
        let is_font = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("ttf") || e.eq_ignore_ascii_case("otf"));
        if !is_font {
            continue;
        }
        if let Some(stem) = path.file_stem().and_then(|s| s.to_str())
            && !stem.is_empty()
            && !stem.starts_with('.')
        {
            out.entry(stem.to_owned()).or_insert(path);
        }
    }
}
