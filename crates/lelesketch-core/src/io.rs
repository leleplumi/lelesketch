//! Project serialization (`.lele`), image import, and PNG / GIF / WAV export.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{BufWriter, Read, Write};
use std::path::Path;

use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use image::codecs::gif::{GifEncoder, Repeat};
use image::codecs::png::PngEncoder;
use image::imageops::FilterType;
use image::{ColorType, Delay, Frame as GifFrame, ImageEncoder, RgbaImage};
use serde::{Deserialize, Serialize};

use crate::audio::AudioTrack;
use crate::canvas::{BlendMode, CanvasBuffer, Rgba, SymmetrySettings};
use crate::document::{LayerTrack, OnionSkinSettings, Project};
use crate::text::TextLayerData;

const MAGIC: &[u8; 5] = b"LELE1";

/// Rendering parameters shared across PNG, PNG sequence, GIF, and MP4 exports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExportOptions {
    /// Integer output multiplier (`1..=8`).
    pub scale: u32,
    /// When `true` and supported by the format (PNG / GIF), omits the project background color.
    pub transparent_bg: bool,
    /// Uses crisp nearest-neighbor scaling (ideal for pixel art); otherwise Triangle/CatmullRom.
    pub nearest_scale: bool,
    /// Expands held frames (`frame_holds`) into repeated numbered frames during sequence/video export.
    pub expand_holds: bool,
}

impl Default for ExportOptions {
    fn default() -> Self {
        Self {
            scale: 1,
            transparent_bg: false,
            nearest_scale: false,
            expand_holds: true,
        }
    }
}

#[derive(Serialize, Deserialize)]
struct ProjectHeader {
    width: u32,
    height: u32,
    fps: f32,
    loop_enabled: bool,
    background: Rgba,
    onion_skin: OnionSkinSettings,
    symmetry: SymmetrySettings,
    frame_holds: Vec<u32>,
    active_frame: usize,
    active_layer: usize,
    next_layer_id: u64,
    next_layer_number: u64,
    layers: Vec<LayerMeta>,
    audio: Option<AudioMeta>,
}

#[derive(Serialize, Deserialize)]
struct LayerMeta {
    id: u64,
    name: String,
    visible: bool,
    locked: bool,
    alpha_lock: bool,
    #[serde(default)]
    clip_to_below: bool,
    #[serde(default)]
    collapsed: bool,
    #[serde(default)]
    is_group: bool,
    #[serde(default)]
    parent_id: Option<u64>,
    opacity: f32,
    blend_mode: BlendMode,
    #[serde(default)]
    text_data: Option<TextLayerData>,
    cel_frames: Vec<usize>,
}

#[derive(Serialize, Deserialize)]
struct AudioMeta {
    name: String,
    sample_rate: u32,
    channels: u16,
    sample_count: usize,
    volume: f32,
    muted: bool,
    offset_frames: i32,
    #[serde(default)]
    trim_start_secs: f64,
    #[serde(default)]
    trim_end_secs: Option<f64>,
}

/// Decodes an external PNG/JPG/GIF/WebP file from bytes into an RGBA [`CanvasBuffer`].
pub fn decode_image_bytes(bytes: &[u8]) -> Result<CanvasBuffer, String> {
    let img = image::load_from_memory(bytes)
        .map_err(|e| format!("Failed to decode image: {e}"))?
        .to_rgba8();
    let (w, h) = img.dimensions();
    CanvasBuffer::from_rgba_vec(w, h, img.into_raw())
        .ok_or_else(|| "Invalid decoded image buffer dimensions".to_owned())
}

/// Decodes image bytes into RGBA8, proportionally downscaling if either dimension exceeds `max_dim`.
pub fn decode_icon_rgba(bytes: &[u8], max_dim: u32) -> Result<(Vec<u8>, u32, u32), String> {
    let img = image::load_from_memory(bytes)
        .map_err(|e| format!("Failed to decode icon image: {e}"))?
        .to_rgba8();
    let (w, h) = img.dimensions();
    let limit = max_dim.max(1);
    if w <= limit && h <= limit {
        return Ok((img.into_raw(), w, h));
    }
    let scale = (limit as f32 / w.max(h) as f32).min(1.0);
    let nw = ((w as f32 * scale).round() as u32).max(1);
    let nh = ((h as f32 * scale).round() as u32).max(1);
    let resized = image::imageops::resize(&img, nw, nh, FilterType::Lanczos3);
    let (rw, rh) = resized.dimensions();
    Ok((resized.into_raw(), rw, rh))
}

/// Serializes `project` to a compact gzip-framed `.lele` byte vector.
pub fn save_project_to_bytes(project: &Project) -> Result<Vec<u8>, String> {
    let layers_meta: Vec<LayerMeta> = project
        .layers
        .iter()
        .map(|l| LayerMeta {
            id: l.id,
            name: l.name.clone(),
            visible: l.visible,
            locked: l.locked,
            alpha_lock: l.alpha_lock,
            clip_to_below: l.clip_to_below,
            collapsed: l.collapsed,
            is_group: l.is_group,
            parent_id: l.parent_id,
            opacity: l.opacity,
            blend_mode: l.blend_mode,
            text_data: l.text_data.clone(),
            cel_frames: l.cels.keys().copied().collect(),
        })
        .collect();

    let audio_meta = project.audio.as_ref().map(|a| AudioMeta {
        name: a.name.clone(),
        sample_rate: a.sample_rate,
        channels: a.channels,
        sample_count: a.samples.len(),
        volume: a.volume,
        muted: a.muted,
        offset_frames: a.offset_frames,
        trim_start_secs: a.trim_start_secs,
        trim_end_secs: a.trim_end_secs,
    });

    let header = ProjectHeader {
        width: project.width,
        height: project.height,
        fps: project.fps,
        loop_enabled: project.loop_enabled,
        background: project.background,
        onion_skin: project.onion_skin,
        symmetry: project.symmetry,
        frame_holds: project.frame_holds.clone(),
        active_frame: project.active_frame,
        active_layer: project.active_layer,
        next_layer_id: project.next_layer_id,
        next_layer_number: project.next_layer_number,
        layers: layers_meta,
        audio: audio_meta,
    };

    let header_json =
        serde_json::to_vec(&header).map_err(|e| format!("Failed to serialize metadata: {e}"))?;
    let header_len = u32::try_from(header_json.len())
        .map_err(|_| "Project metadata exceeded size limit".to_owned())?;

    let mut payload_encoder = GzEncoder::new(Vec::new(), Compression::fast());
    for layer in &project.layers {
        for buf in layer.cels.values() {
            payload_encoder
                .write_all(buf.as_bytes())
                .map_err(|e| format!("Failed to compress cel buffer: {e}"))?;
        }
    }
    if let Some(audio) = &project.audio {
        for &s in &audio.samples {
            payload_encoder
                .write_all(&s.to_le_bytes())
                .map_err(|e| format!("Failed to compress audio samples: {e}"))?;
        }
    }
    let compressed_payload = payload_encoder
        .finish()
        .map_err(|e| format!("Failed to finalize .lele archive: {e}"))?;

    let mut out = Vec::with_capacity(9 + header_json.len() + compressed_payload.len());
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&header_len.to_le_bytes());
    out.extend_from_slice(&header_json);
    out.extend_from_slice(&compressed_payload);
    Ok(out)
}

/// Deserializes a `.lele` project from bytes.
pub fn load_project_from_bytes(bytes: &[u8]) -> Result<Project, String> {
    if bytes.len() < 9 || &bytes[0..5] != MAGIC {
        return Err("Unsupported or corrupted .lele project file".to_owned());
    }
    let header_len = u32::from_le_bytes([bytes[5], bytes[6], bytes[7], bytes[8]]) as usize;
    let header_end = 9usize
        .checked_add(header_len)
        .filter(|&end| end <= bytes.len())
        .ok_or_else(|| "Truncated .lele project metadata".to_owned())?;

    let header: ProjectHeader = serde_json::from_slice(&bytes[9..header_end])
        .map_err(|e| format!("Invalid .lele metadata: {e}"))?;

    let mut decoder = GzDecoder::new(&bytes[header_end..]);
    let cel_byte_len = (header.width as usize)
        .checked_mul(header.height as usize)
        .and_then(|px| px.checked_mul(4))
        .ok_or_else(|| "Project dimensions overflow".to_owned())?;

    let mut layers = Vec::with_capacity(header.layers.len());
    for lm in header.layers {
        let mut cels = BTreeMap::new();
        for frame_idx in lm.cel_frames {
            let mut raw = vec![0_u8; cel_byte_len];
            decoder
                .read_exact(&mut raw)
                .map_err(|e| format!("Failed to read cel data: {e}"))?;
            let buf = CanvasBuffer::from_rgba_vec(header.width, header.height, raw)
                .ok_or_else(|| "Invalid cel buffer size".to_owned())?;
            cels.insert(frame_idx, buf);
        }
        layers.push(LayerTrack {
            id: lm.id,
            name: lm.name,
            visible: lm.visible,
            locked: lm.locked,
            alpha_lock: lm.alpha_lock,
            clip_to_below: lm.clip_to_below,
            collapsed: lm.collapsed,
            is_group: lm.is_group,
            parent_id: lm.parent_id,
            opacity: lm.opacity,
            blend_mode: lm.blend_mode,
            text_data: lm.text_data,
            cels,
        });
    }

    let audio = if let Some(am) = header.audio {
        let mut raw_audio = vec![0_u8; am.sample_count.saturating_mul(4)];
        decoder
            .read_exact(&mut raw_audio)
            .map_err(|e| format!("Failed to read project audio: {e}"))?;
        let (chunks, _) = raw_audio.as_chunks::<4>();
        let samples: Vec<f32> = chunks.iter().map(|&b| f32::from_le_bytes(b)).collect();
        let mut track = AudioTrack::new(am.name, am.sample_rate, am.channels, samples);
        track.volume = am.volume;
        track.muted = am.muted;
        track.offset_frames = am.offset_frames;
        track.trim_start_secs = am.trim_start_secs;
        track.trim_end_secs = am.trim_end_secs;
        Some(track)
    } else {
        None
    };

    let frame_count = header.frame_holds.len().max(1);
    let layer_count = layers.len().max(1);
    Ok(Project {
        width: header.width,
        height: header.height,
        fps: header.fps.clamp(1.0, 60.0),
        loop_enabled: header.loop_enabled,
        background: header.background,
        onion_skin: header.onion_skin,
        symmetry: header.symmetry,
        frame_holds: if header.frame_holds.is_empty() {
            vec![1]
        } else {
            header.frame_holds
        },
        layers,
        audio,
        active_frame: header.active_frame.min(frame_count - 1),
        active_layer: header.active_layer.min(layer_count - 1),
        next_layer_id: header.next_layer_id,
        next_layer_number: header.next_layer_number,
    })
}

/// Saves `project` to disk at `path`.
pub fn save_project_to_file(project: &Project, path: &Path) -> Result<(), String> {
    let bytes = save_project_to_bytes(project)?;
    std::fs::write(path, bytes).map_err(|e| format!("Failed to write .lele file: {e}"))
}

/// Loads a `.lele` project from disk at `path`.
pub fn load_project_from_file(path: &Path) -> Result<Project, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("Failed to read .lele file: {e}"))?;
    load_project_from_bytes(&bytes)
}

/// Renders and optionally scales `frame_idx` into an [`RgbaImage`] ready for export.
#[must_use]
pub fn render_export_rgba_image(
    project: &Project,
    frame_idx: usize,
    opts: &ExportOptions,
) -> RgbaImage {
    let flat = project.render_frame_flat(frame_idx, opts.transparent_bg);
    let base = RgbaImage::from_raw(flat.width(), flat.height(), flat.as_bytes().to_vec())
        .expect("flat canvas buffer matches width * height * 4");
    let scale = opts.scale.clamp(1, 8);
    if scale == 1 {
        return base;
    }
    let filter = if opts.nearest_scale {
        FilterType::Nearest
    } else {
        FilterType::Triangle
    };
    image::imageops::resize(&base, flat.width() * scale, flat.height() * scale, filter)
}

/// Exports a single flattened frame as a PNG file.
pub fn export_png_to_file(
    project: &Project,
    frame_idx: usize,
    path: &Path,
    opts: &ExportOptions,
) -> Result<(), String> {
    let img = render_export_rgba_image(project, frame_idx, opts);
    let file = File::create(path).map_err(|e| format!("Failed to create PNG file: {e}"))?;
    let writer = BufWriter::new(file);
    PngEncoder::new(writer)
        .write_image(
            img.as_raw(),
            img.width(),
            img.height(),
            ColorType::Rgba8.into(),
        )
        .map_err(|e| format!("Failed to encode PNG: {e}"))
}

/// Exports all frames into `dir` as `<stem>_0001.png`, returning the number of files written.
pub fn export_png_sequence(
    project: &Project,
    dir: &Path,
    stem: &str,
    opts: &ExportOptions,
) -> Result<usize, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("Failed to create output directory: {e}"))?;
    let mut seq_idx = 1usize;
    for (frame_idx, &hold) in project.frame_holds.iter().enumerate() {
        let img = render_export_rgba_image(project, frame_idx, opts);
        let repeat = if opts.expand_holds { hold.max(1) } else { 1 };
        for _ in 0..repeat {
            let filename = format!("{stem}_{seq_idx:04}.png");
            let file_path = dir.join(filename);
            let file =
                File::create(&file_path).map_err(|e| format!("Failed to create PNG file: {e}"))?;
            let writer = BufWriter::new(file);
            PngEncoder::new(writer)
                .write_image(
                    img.as_raw(),
                    img.width(),
                    img.height(),
                    ColorType::Rgba8.into(),
                )
                .map_err(|e| format!("Failed to encode PNG: {e}"))?;
            seq_idx += 1;
        }
    }
    Ok(seq_idx - 1)
}

/// Exports the full animation as an animated `.gif` respecting FPS, holds, and loop setting.
pub fn export_gif_to_file(
    project: &Project,
    path: &Path,
    opts: &ExportOptions,
) -> Result<(), String> {
    let file = File::create(path).map_err(|e| format!("Failed to create GIF file: {e}"))?;
    let writer = BufWriter::new(file);
    let mut encoder = GifEncoder::new_with_speed(writer, 10);
    let repeat = if project.loop_enabled {
        Repeat::Infinite
    } else {
        Repeat::Finite(0)
    };
    encoder
        .set_repeat(repeat)
        .map_err(|e| format!("Failed to set GIF repeat: {e}"))?;

    let fps = project.fps.max(1.0);
    for (frame_idx, &hold) in project.frame_holds.iter().enumerate() {
        let img = render_export_rgba_image(project, frame_idx, opts);
        let ms = ((f64::from(hold.max(1)) * 1000.0) / f64::from(fps))
            .round()
            .clamp(10.0, 60_000.0) as u32;
        let frame = GifFrame::from_parts(img, 0, 0, Delay::from_numer_denom_ms(ms, 1));
        encoder
            .encode_frame(frame)
            .map_err(|e| format!("Failed to encode GIF frame: {e}"))?;
    }
    Ok(())
}

/// Parses hex colors (`#RRGGBB`, `RRGGBB`, or `#RRGGBBAA` per line or space-separated).
#[must_use]
pub fn parse_hex_palette(text: &str) -> Vec<Rgba> {
    let mut out = Vec::new();
    for raw_tok in text.split(|c: char| c.is_whitespace() || c == ',' || c == ';') {
        let hex = raw_tok.trim().trim_start_matches('#');
        if hex.len() == 6
            && let (Ok(r), Ok(g), Ok(b)) = (
                u8::from_str_radix(&hex[0..2], 16),
                u8::from_str_radix(&hex[2..4], 16),
                u8::from_str_radix(&hex[4..6], 16),
            )
        {
            out.push(Rgba::new(r, g, b, 255));
        } else if hex.len() == 8
            && let (Ok(r), Ok(g), Ok(b), Ok(a)) = (
                u8::from_str_radix(&hex[0..2], 16),
                u8::from_str_radix(&hex[2..4], 16),
                u8::from_str_radix(&hex[4..6], 16),
                u8::from_str_radix(&hex[6..8], 16),
            )
        {
            out.push(Rgba::new(r, g, b, a));
        }
    }
    out
}

/// Formats `colors` as newline-separated `#RRGGBB` hex lines.
#[must_use]
pub fn format_hex_palette(colors: &[Rgba]) -> String {
    let mut out = String::new();
    for c in colors {
        out.push_str(&format!("#{:02X}{:02X}{:02X}\n", c.r, c.g, c.b));
    }
    out
}

/// Parses a GIMP Palette (`.gpl`) file into RGBA swatches.
#[must_use]
pub fn parse_gpl_palette(text: &str) -> Vec<Rgba> {
    let mut out = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty()
            || trimmed.starts_with('#')
            || trimmed.starts_with("GIMP")
            || trimmed.starts_with("Name:")
            || trimmed.starts_with("Columns:")
        {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        if let (Some(rs), Some(gs), Some(bs)) = (parts.next(), parts.next(), parts.next())
            && let (Ok(r), Ok(g), Ok(b)) = (rs.parse::<u8>(), gs.parse::<u8>(), bs.parse::<u8>())
        {
            out.push(Rgba::new(r, g, b, 255));
        }
    }
    out
}

/// Formats `colors` in standard GIMP Palette (`.gpl`) format.
#[must_use]
pub fn format_gpl_palette(name: &str, colors: &[Rgba]) -> String {
    let mut out = format!("GIMP Palette\nName: {name}\nColumns: 8\n#\n");
    for (idx, c) in colors.iter().enumerate() {
        out.push_str(&format!(
            "{:3} {:3} {:3}\tColor {}\n",
            c.r,
            c.g,
            c.b,
            idx + 1
        ));
    }
    out
}

/// Extracts up to `max_colors` dominant distinct opaque colors from `buf`.
#[must_use]
pub fn extract_canvas_palette(buf: &CanvasBuffer, max_colors: usize) -> Vec<Rgba> {
    let cap = max_colors.max(1);
    let bytes = buf.as_bytes();
    let total_px = (bytes.len() / 4).max(1);
    // Stride large images so extraction finishes in < 5ms even at 4K
    let stride = (total_px / 120_000).max(1);
    #[derive(Default)]
    struct Bucket {
        sum_r: u64,
        sum_g: u64,
        sum_b: u64,
        count: usize,
    }
    let mut buckets: BTreeMap<(u8, u8, u8), Bucket> = BTreeMap::new();
    let (chunks, _) = bytes.as_chunks::<4>();
    for px in chunks.iter().step_by(stride) {
        if px[3] < 32 {
            continue;
        }
        let key = (px[0] / 12, px[1] / 12, px[2] / 12);
        let entry = buckets.entry(key).or_default();
        entry.sum_r += u64::from(px[0]);
        entry.sum_g += u64::from(px[1]);
        entry.sum_b += u64::from(px[2]);
        entry.count += 1;
    }
    let mut ranked: Vec<(usize, Rgba)> = buckets
        .into_values()
        .map(|b| {
            let c = b.count as u64;
            (
                b.count,
                Rgba::new(
                    (b.sum_r / c) as u8,
                    (b.sum_g / c) as u8,
                    (b.sum_b / c) as u8,
                    255,
                ),
            )
        })
        .collect();
    ranked.sort_by_key(|a| std::cmp::Reverse(a.0));

    let mut out: Vec<Rgba> = Vec::with_capacity(cap);
    for (_, col) in &ranked {
        if out.len() >= cap {
            break;
        }
        let too_close = out.iter().any(|existing| {
            let dr = i32::from(col.r) - i32::from(existing.r);
            let dg = i32::from(col.g) - i32::from(existing.g);
            let db = i32::from(col.b) - i32::from(existing.b);
            dr * dr + dg * dg + db * db < 750
        });
        if !too_close {
            out.push(*col);
        }
    }
    if out.len() < cap {
        for (_, col) in ranked {
            if out.len() >= cap {
                break;
            }
            if !out.contains(&col) {
                out.push(col);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas::BrushSettings;

    #[test]
    fn lele_project_roundtrip_preserves_layers_cels_and_audio() {
        let mut project = Project::new(16, 12);
        project.fps = 24.0;
        project.loop_enabled = false;
        let brush = BrushSettings::default();
        project.draw_stroke_segment(2.0, 2.0, 12.0, 8.0, &brush, None);
        project.add_layer("Lineart");
        project.add_frame_after_active();
        project.frame_holds[1] = 3;
        project.audio = Some(AudioTrack::new("voice", 8000, 1, vec![0.25, -0.5, 0.75]));

        let bytes = save_project_to_bytes(&project).expect("save bytes");
        let loaded = load_project_from_bytes(&bytes).expect("load bytes");

        assert_eq!((loaded.width, loaded.height), (16, 12));
        assert!((loaded.fps - 24.0).abs() < 1e-5);
        assert!(!loaded.loop_enabled);
        assert_eq!(loaded.layers.len(), 2);
        assert_eq!(loaded.frame_holds, vec![1, 3]);
        assert!(loaded.layers[0].resolved_cel(0).unwrap().1.has_ink());
        let audio = loaded.audio.expect("audio restored");
        assert_eq!(audio.name, "voice");
        assert_eq!(audio.samples.len(), 3);
    }

    #[test]
    fn gif_and_png_sequence_export_produce_valid_outputs() {
        let mut project = Project::new(8, 8);
        let brush = BrushSettings::default();
        project.draw_stroke_segment(1.0, 1.0, 6.0, 6.0, &brush, None);
        project.add_frame_after_active();
        project.frame_holds[1] = 2;

        let dir = std::env::temp_dir().join("lelesketch_io_test");
        let _ = std::fs::remove_dir_all(&dir);
        let opts = ExportOptions {
            scale: 2,
            transparent_bg: false,
            nearest_scale: true,
            expand_holds: true,
        };
        let count = export_png_sequence(&project, &dir, "shot", &opts).expect("png seq");
        assert_eq!(count, 3);
        assert!(dir.join("shot_0001.png").exists());
        assert!(dir.join("shot_0003.png").exists());

        let gif_path = dir.join("anim.gif");
        export_gif_to_file(&project, &gif_path, &opts).expect("gif");
        let gif_bytes = std::fs::read(&gif_path).expect("read gif");
        assert!(gif_bytes.starts_with(b"GIF8"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn palette_hex_gpl_and_extract_work() {
        let colors = vec![Rgba::new(255, 40, 60, 255), Rgba::new(30, 180, 240, 255)];
        let hex = format_hex_palette(&colors);
        assert_eq!(parse_hex_palette(&hex), colors);
        let gpl = format_gpl_palette("Test", &colors);
        assert_eq!(parse_gpl_palette(&gpl), colors);

        let mut buf = CanvasBuffer::new(16, 16);
        for y in 0..8 {
            for x in 0..16 {
                buf.set_pixel_unchecked(x, y, colors[0]);
            }
        }
        for y in 8..16 {
            for x in 0..16 {
                buf.set_pixel_unchecked(x, y, colors[1]);
            }
        }
        let extracted = extract_canvas_palette(&buf, 8);
        assert_eq!(extracted.len(), 2);
    }
}
