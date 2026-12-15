//! System clipboard integration for copying and pasting raster images across apps.

use std::borrow::Cow;
use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

use arboard::{Clipboard, ImageData};
use lelesketch_core::{CanvasBuffer, decode_image_bytes};

/// Persistent OS clipboard handle + signature of the last internal image placed on it.
#[derive(Default)]
pub(crate) struct OsClipboardBridge {
    inner: Option<Clipboard>,
    last_copied_sig: Option<u64>,
}

impl OsClipboardBridge {
    fn clipboard(&mut self) -> Option<&mut Clipboard> {
        if self.inner.is_none() {
            self.inner = Clipboard::new().ok();
        }
        self.inner.as_mut()
    }

    /// Writes `buf` as an RGBA bitmap to the OS clipboard.
    pub(crate) fn write_image(&mut self, buf: &CanvasBuffer) {
        let w = buf.width() as usize;
        let h = buf.height() as usize;
        if w == 0 || h == 0 {
            return;
        }
        let sig = hash_rgba(w, h, buf.as_bytes());
        let Some(cb) = self.clipboard() else {
            return;
        };
        let data = ImageData {
            width: w,
            height: h,
            bytes: Cow::Borrowed(buf.as_bytes()),
        };
        if cb.set_image(data).is_ok() {
            self.last_copied_sig = Some(sig);
        }
    }

    /// Reads an image (bitmap, copied image file, or file URI/path) from the OS clipboard.
    ///
    /// Returns `(buffer, matches_last_internal_copy)` where the boolean is `true` if the
    /// clipboard still holds the exact image most recently written by [`Self::write_image`].
    pub(crate) fn read_image(&mut self) -> Option<(CanvasBuffer, bool)> {
        let last_sig = self.last_copied_sig;
        let cb = self.clipboard()?;

        if let Ok(img) = cb.get_image()
            && let (Ok(w), Ok(h)) = (u32::try_from(img.width), u32::try_from(img.height))
            && w > 0
            && h > 0
        {
            let raw = img.bytes.into_owned();
            let sig = hash_rgba(w as usize, h as usize, &raw);
            if let Some(buf) = CanvasBuffer::from_rgba_vec(w, h, raw) {
                return Some((buf, last_sig == Some(sig)));
            }
        }

        if let Ok(files) = cb.get().file_list() {
            for path in files {
                if let Some(buf) = load_supported_image_file(&path) {
                    return Some((buf, false));
                }
            }
        }

        if let Ok(text) = cb.get_text()
            && let Some(path) = parse_image_file_candidate(&text)
            && let Some(buf) = load_supported_image_file(&path)
        {
            return Some((buf, false));
        }

        None
    }
}

fn load_supported_image_file(path: &Path) -> Option<CanvasBuffer> {
    if !is_supported_image_path(path) || !path.is_file() {
        return None;
    }
    let bytes = fs::read(path).ok()?;
    decode_image_bytes(&bytes).ok()
}

fn is_supported_image_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| {
            matches!(
                ext.to_ascii_lowercase().as_str(),
                "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp"
            )
        })
}

/// Parses a single clipboard text line or `file://` URI into a candidate local image path.
pub(crate) fn parse_image_file_candidate(raw: &str) -> Option<PathBuf> {
    let first_line = raw
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty() && !line.starts_with('#'))?;
    let unquoted = first_line
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .or_else(|| {
            first_line
                .strip_prefix('\'')
                .and_then(|s| s.strip_suffix('\''))
        })
        .unwrap_or(first_line);

    let path_str = if let Some(rest) = unquoted.strip_prefix("file://") {
        let stripped_host = rest.strip_prefix("localhost").unwrap_or(rest);
        let decoded = percent_decode(stripped_host);
        // Normalize `file:///C:/foo.png` -> `C:/foo.png` while preserving `/home/...`
        let bytes = decoded.as_bytes();
        if bytes.len() >= 3
            && bytes[0] == b'/'
            && bytes[1].is_ascii_alphabetic()
            && bytes[2] == b':'
        {
            decoded[1..].to_owned()
        } else {
            decoded
        }
    } else if unquoted.contains("://") {
        return None;
    } else {
        unquoted.to_owned()
    };

    let path = PathBuf::from(path_str);
    is_supported_image_path(&path).then_some(path)
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut idx = 0;
    while idx < bytes.len() {
        if bytes[idx] == b'%'
            && idx + 2 < bytes.len()
            && let (Some(hi), Some(lo)) = (hex_val(bytes[idx + 1]), hex_val(bytes[idx + 2]))
        {
            out.push((hi << 4) | lo);
            idx += 3;
            continue;
        }
        out.push(bytes[idx]);
        idx += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn hash_rgba(width: usize, height: usize, bytes: &[u8]) -> u64 {
    let mut hasher = DefaultHasher::new();
    width.hash(&mut hasher);
    height.hash(&mut hasher);
    bytes.len().hash(&mut hasher);
    // Hash sampled stride + full small buffers to stay O(1) on huge screenshots.
    if bytes.len() <= 65_536 {
        bytes.hash(&mut hasher);
    } else {
        let step = (bytes.len() / 4096).max(1);
        for chunk in bytes.chunks(16).step_by(step) {
            chunk.hash(&mut hasher);
        }
        bytes[bytes.len() - 64..].hash(&mut hasher);
    }
    hasher.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_file_uris_and_local_image_paths() {
        assert_eq!(
            parse_image_file_candidate("file:///home/noelle/Minha%20Foto.png"),
            Some(PathBuf::from("/home/noelle/Minha Foto.png"))
        );
        assert_eq!(
            parse_image_file_candidate("file:///C:/Users/Test/pic%201.webp"),
            Some(PathBuf::from("C:/Users/Test/pic 1.webp"))
        );
        assert_eq!(
            parse_image_file_candidate("\"C:\\images\\sketch.jpg\""),
            Some(PathBuf::from("C:\\images\\sketch.jpg"))
        );
        assert_eq!(
            parse_image_file_candidate("https://example.com/a.png"),
            None
        );
        assert_eq!(parse_image_file_candidate("hello world"), None);
    }
}
