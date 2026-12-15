//! Anti-aliased text rasterization onto raster canvas buffers via `ab_glyph`.

use ab_glyph::{Font, FontRef, PxScale, ScaleFont};
use serde::{Deserialize, Serialize};

use crate::canvas::{CanvasBuffer, DirtyRect, Rgba};
use crate::selection::SelectionMask;

/// Persistent metadata for a dedicated editable text-only layer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TextLayerData {
    pub text: String,
    pub origin_x: f32,
    pub origin_y: f32,
    pub font_size: f32,
    pub color: Rgba,
    #[serde(default)]
    pub font_name: String,
}

/// Layout metrics returned by [`measure_text_box`].
#[must_use]
pub fn is_valid_font_bytes(bytes: &[u8]) -> bool {
    FontRef::try_from_slice(bytes).is_ok()
}

/// Visual layout metrics returned by [`measure_text_box`] for on-canvas cursor & box display.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextLayoutMetrics {
    pub width: f32,
    pub height: f32,
    pub line_height: f32,
    pub caret_x: f32,
    pub caret_y: f32,
}

/// Measures bounding box and trailing caret position of multi-line UTF-8 text.
#[must_use]
pub fn measure_text_box(font_bytes: &[u8], text: &str, font_size: f32) -> TextLayoutMetrics {
    let clamped_size = font_size.clamp(6.0, 256.0);
    let Some(font) = FontRef::try_from_slice(font_bytes).ok() else {
        let lines = text.split('\n').count().max(1);
        let lh = clamped_size * 1.2;
        return TextLayoutMetrics {
            width: 24.0,
            height: lh * lines as f32,
            line_height: lh,
            caret_x: 0.0,
            caret_y: lh * (lines.saturating_sub(1)) as f32,
        };
    };
    let scale = PxScale::from(clamped_size);
    let scaled = font.as_scaled(scale);
    let line_height = (scaled.height() + scaled.line_gap().max(2.0)).max(clamped_size);

    let mut max_w = 18.0f32;
    let mut caret_x = 0.0f32;
    let mut caret_y = 0.0f32;
    let mut line_count = 0usize;

    for (line_idx, line) in text.split('\n').enumerate() {
        line_count += 1;
        let mut cursor_x = 0.0f32;
        let mut prev_id = None;
        for ch in line.chars() {
            let gid = font.glyph_id(ch);
            if let Some(prev) = prev_id {
                cursor_x += scaled.kern(prev, gid);
            }
            prev_id = Some(gid);
            cursor_x += scaled.h_advance(gid);
        }
        max_w = max_w.max(cursor_x + 8.0);
        caret_x = cursor_x;
        caret_y = line_idx as f32 * line_height;
    }

    TextLayoutMetrics {
        width: max_w,
        height: (line_count.max(1) as f32) * line_height,
        line_height,
        caret_x,
        caret_y,
    }
}

/// Parameters for stamping anti-aliased text onto a raster cel.
pub struct TextStamp<'a> {
    pub font_bytes: &'a [u8],
    pub text: &'a str,
    pub origin_x: f32,
    pub origin_y: f32,
    pub font_size: f32,
    pub color: Rgba,
}

/// Rasterizes UTF-8 multi-line text onto `dst`.
pub fn rasterize_text(
    dst: &mut CanvasBuffer,
    stamp: &TextStamp<'_>,
    alpha_lock: bool,
    selection: Option<&SelectionMask>,
) -> Option<DirtyRect> {
    if stamp.text.trim().is_empty() {
        return None;
    }
    let font = FontRef::try_from_slice(stamp.font_bytes).ok()?;
    let scale = PxScale::from(stamp.font_size.clamp(6.0, 256.0));
    let scaled = font.as_scaled(scale);
    let line_height = scaled.height() + scaled.line_gap().max(2.0);

    let mut dirty: Option<DirtyRect> = None;
    for (line_idx, line) in stamp.text.lines().enumerate() {
        let baseline_y = stamp.origin_y + scaled.ascent() + line_idx as f32 * line_height;
        let mut cursor_x = stamp.origin_x;
        let mut prev_id = None;

        for ch in line.chars() {
            let glyph_id = font.glyph_id(ch);
            if let Some(prev) = prev_id {
                cursor_x += scaled.kern(prev, glyph_id);
            }
            prev_id = Some(glyph_id);

            let glyph =
                glyph_id.with_scale_and_position(scale, ab_glyph::point(cursor_x, baseline_y));
            cursor_x += scaled.h_advance(glyph_id);

            let Some(outlined) = font.outline_glyph(glyph) else {
                continue;
            };
            let bounds = outlined.px_bounds();
            let mut min_x = i32::MAX;
            let mut max_x = i32::MIN;
            let mut min_y = i32::MAX;
            let mut max_y = i32::MIN;

            outlined.draw(|gx, gy, coverage| {
                if coverage <= 0.01 {
                    return;
                }
                let px = bounds.min.x.floor() as i32 + gx as i32;
                let py = bounds.min.y.floor() as i32 + gy as i32;
                if px < 0 || py < 0 || px >= dst.width() as i32 || py >= dst.height() as i32 {
                    return;
                }
                let ux = px as u32;
                let uy = py as u32;
                if let Some(sel) = selection
                    && !sel.contains(ux, uy)
                {
                    return;
                }
                if alpha_lock && dst.pixel(ux, uy).is_none_or(|p| p.a == 0) {
                    return;
                }
                let existing_a = dst.pixel(ux, uy).map_or(0, |p| p.a);
                let src = Rgba::new(
                    stamp.color.r,
                    stamp.color.g,
                    stamp.color.b,
                    ((f32::from(stamp.color.a) * coverage).round()).clamp(0.0, 255.0) as u8,
                );
                dst.blend_pixel_at(ux, uy, src, 1.0);
                if alpha_lock && let Some(mut updated) = dst.pixel(ux, uy) {
                    updated.a = existing_a;
                    dst.set_pixel_unchecked(ux, uy, updated);
                }
                min_x = min_x.min(px);
                max_x = max_x.max(px);
                min_y = min_y.min(py);
                max_y = max_y.max(py);
            });

            if min_x <= max_x
                && min_y <= max_y
                && let Some(r) = DirtyRect::from_inclusive_bounds(
                    min_x,
                    min_y,
                    max_x,
                    max_y,
                    dst.width(),
                    dst.height(),
                )
            {
                dirty = Some(match dirty {
                    Some(prev) => prev.union(r),
                    None => r,
                });
            }
        }
    }

    dirty
}
