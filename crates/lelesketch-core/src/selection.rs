//! Selection masks (rectangular & lasso) and non-destructive floating transforms.

use crate::canvas::{CanvasBuffer, DirtyRect, Rgba};

/// Pixel-level selection mask aligned to canvas dimensions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectionMask {
    pub width: u32,
    pub height: u32,
    pub bounds: DirtyRect,
    mask: Vec<bool>,
}

impl SelectionMask {
    /// Creates a rectangular selection clamped to canvas bounds.
    #[must_use]
    pub fn from_rect(
        x0: i32,
        y0: i32,
        x1: i32,
        y1: i32,
        canvas_w: u32,
        canvas_h: u32,
    ) -> Option<Self> {
        let min_x = x0.min(x1);
        let max_x = x0.max(x1);
        let min_y = y0.min(y1);
        let max_y = y0.max(y1);
        let bounds =
            DirtyRect::from_inclusive_bounds(min_x, min_y, max_x, max_y, canvas_w, canvas_h)?;
        if bounds.width < 2 || bounds.height < 2 {
            return None;
        }
        let mut mask = vec![false; (canvas_w as usize) * (canvas_h as usize)];
        for py in bounds.y..(bounds.y + bounds.height) {
            let row_start = (py as usize) * (canvas_w as usize);
            for px in bounds.x..(bounds.x + bounds.width) {
                mask[row_start + px as usize] = true;
            }
        }
        Some(Self {
            width: canvas_w,
            height: canvas_h,
            bounds,
            mask,
        })
    }

    /// Rasterizes a closed polygon lasso into a [`SelectionMask`].
    #[must_use]
    pub fn from_polygon(points: &[(f32, f32)], canvas_w: u32, canvas_h: u32) -> Option<Self> {
        if points.len() < 3 || canvas_w == 0 || canvas_h == 0 {
            return None;
        }
        let (mut min_xf, mut max_xf) = (f32::INFINITY, f32::NEG_INFINITY);
        let (mut min_yf, mut max_yf) = (f32::INFINITY, f32::NEG_INFINITY);
        for &(x, y) in points {
            min_xf = min_xf.min(x);
            max_xf = max_xf.max(x);
            min_yf = min_yf.min(y);
            max_yf = max_yf.max(y);
        }
        let scan_bounds = DirtyRect::from_inclusive_bounds(
            min_xf.floor() as i32,
            min_yf.floor() as i32,
            max_xf.ceil() as i32,
            max_yf.ceil() as i32,
            canvas_w,
            canvas_h,
        )?;

        let mut mask = vec![false; (canvas_w as usize) * (canvas_h as usize)];
        let mut actual_min_x = u32::MAX;
        let mut actual_max_x = 0u32;
        let mut actual_min_y = u32::MAX;
        let mut actual_max_y = 0u32;
        let mut nodes = Vec::with_capacity(16);

        for py in scan_bounds.y..(scan_bounds.y + scan_bounds.height) {
            let sy = py as f32 + 0.5;
            nodes.clear();
            let mut j = points.len() - 1;
            for i in 0..points.len() {
                let (xi, yi) = points[i];
                let (xj, yj) = points[j];
                if (yi < sy && yj >= sy) || (yj < sy && yi >= sy) {
                    let x_int = xi + (sy - yi) / (yj - yi) * (xj - xi);
                    nodes.push(x_int);
                }
                j = i;
            }
            nodes.sort_by(f32::total_cmp);

            let row_start = (py as usize) * (canvas_w as usize);
            let (pairs, _) = nodes.as_chunks::<2>();
            for pair in pairs {
                let x_start = pair[0].floor().max(scan_bounds.x as f32) as u32;
                let x_end = pair[1]
                    .ceil()
                    .min((scan_bounds.x + scan_bounds.width) as f32)
                    as u32;
                for px in x_start..x_end {
                    mask[row_start + px as usize] = true;
                    actual_min_x = actual_min_x.min(px);
                    actual_max_x = actual_max_x.max(px);
                    actual_min_y = actual_min_y.min(py);
                    actual_max_y = actual_max_y.max(py);
                }
            }
        }

        if actual_min_x > actual_max_x || actual_min_y > actual_max_y {
            return None;
        }
        Some(Self {
            width: canvas_w,
            height: canvas_h,
            bounds: DirtyRect {
                x: actual_min_x,
                y: actual_min_y,
                width: actual_max_x - actual_min_x + 1,
                height: actual_max_y - actual_min_y + 1,
            },
            mask,
        })
    }

    #[must_use]
    pub fn contains(&self, x: u32, y: u32) -> bool {
        if x >= self.width || y >= self.height {
            return false;
        }
        self.mask[(y as usize) * (self.width as usize) + (x as usize)]
    }

    /// Extracts merged pixel-boundary segments `((x0, y0), (x1, y1))` for marching-ants rendering.
    #[must_use]
    pub fn boundary_segments(&self) -> Vec<((u32, u32), (u32, u32))> {
        let mut segments = Vec::new();
        let x0 = self.bounds.x;
        let y0 = self.bounds.y;
        let x1 = (x0 + self.bounds.width).min(self.width);
        let y1 = (y0 + self.bounds.height).min(self.height);

        // Horizontal boundary edges
        for y in y0..=y1 {
            let mut run_start: Option<u32> = None;
            for x in x0..x1 {
                let above = y > 0 && self.contains(x, y - 1);
                let below = y < self.height && self.contains(x, y);
                if above != below {
                    if run_start.is_none() {
                        run_start = Some(x);
                    }
                } else if let Some(sx) = run_start.take() {
                    segments.push(((sx, y), (x, y)));
                }
            }
            if let Some(sx) = run_start {
                segments.push(((sx, y), (x1, y)));
            }
        }

        // Vertical boundary edges
        for x in x0..=x1 {
            let mut run_start: Option<u32> = None;
            for y in y0..y1 {
                let left = x > 0 && self.contains(x - 1, y);
                let right = x < self.width && self.contains(x, y);
                if left != right {
                    if run_start.is_none() {
                        run_start = Some(y);
                    }
                } else if let Some(sy) = run_start.take() {
                    segments.push(((x, sy), (x, y)));
                }
            }
            if let Some(sy) = run_start {
                segments.push(((x, sy), (x, y1)));
            }
        }

        segments
    }

    /// Copies the selected pixels into a tight buffer matching non-transparent bounds.
    ///
    /// Returns `(buffer, origin_x, origin_y)`.
    #[must_use]
    pub fn copy_tight_from(&self, src: &CanvasBuffer) -> Option<(CanvasBuffer, u32, u32)> {
        if src.width() != self.width || src.height() != self.height {
            return None;
        }
        let mut min_x = u32::MAX;
        let mut min_y = u32::MAX;
        let mut max_x = 0u32;
        let mut max_y = 0u32;

        let src_bytes = src.as_bytes();
        let stride = self.width as usize;
        for sy in self.bounds.y..(self.bounds.y + self.bounds.height) {
            let row_off = (sy as usize) * stride;
            for sx in self.bounds.x..(self.bounds.x + self.bounds.width) {
                let m_idx = row_off + sx as usize;
                if self.mask[m_idx] && src_bytes[m_idx * 4 + 3] > 0 {
                    min_x = min_x.min(sx);
                    min_y = min_y.min(sy);
                    max_x = max_x.max(sx);
                    max_y = max_y.max(sy);
                }
            }
        }

        if min_x > max_x || min_y > max_y {
            return None;
        }
        let w = max_x - min_x + 1;
        let h = max_y - min_y + 1;
        let mut out = CanvasBuffer::new(w, h);
        let out_bytes = out.as_bytes_mut();
        for ly in 0..h {
            let sy = min_y + ly;
            let src_row_off = (sy as usize) * stride;
            let out_row_off = (ly as usize) * (w as usize);
            for lx in 0..w {
                let sx = min_x + lx;
                let m_idx = src_row_off + sx as usize;
                if self.mask[m_idx] {
                    let s_i = m_idx * 4;
                    if src_bytes[s_i + 3] > 0 {
                        let d_i = (out_row_off + lx as usize) * 4;
                        out_bytes[d_i..d_i + 4].copy_from_slice(&src_bytes[s_i..s_i + 4]);
                    }
                }
            }
        }
        Some((out, min_x, min_y))
    }

    /// Copies the selected pixels into a tight buffer matching `self.bounds`.
    #[must_use]
    pub fn copy_from(&self, src: &CanvasBuffer) -> Option<CanvasBuffer> {
        if src.width() != self.width || src.height() != self.height {
            return None;
        }
        let mut out = CanvasBuffer::new(self.bounds.width, self.bounds.height);
        let mut has_any = false;
        for ly in 0..self.bounds.height {
            let sy = self.bounds.y + ly;
            for lx in 0..self.bounds.width {
                let sx = self.bounds.x + lx;
                if self.contains(sx, sy)
                    && let Some(px) = src.pixel(sx, sy)
                    && px.a > 0
                {
                    out.set_pixel_unchecked(lx, ly, px);
                    has_any = true;
                }
            }
        }
        has_any.then_some(out)
    }

    /// Clears selected pixels on `buf` to transparent and returns `self.bounds`.
    pub fn clear_on(&self, buf: &mut CanvasBuffer) -> Option<DirtyRect> {
        if buf.width() != self.width || buf.height() != self.height {
            return None;
        }
        for ly in 0..self.bounds.height {
            let sy = self.bounds.y + ly;
            for lx in 0..self.bounds.width {
                let sx = self.bounds.x + lx;
                if self.contains(sx, sy) {
                    buf.set_pixel_unchecked(sx, sy, Rgba::TRANSPARENT);
                }
            }
        }
        Some(self.bounds)
    }
}

/// Interactive floating transform state (move, scale, rotate, flip H/V) before commit.
#[derive(Debug, Clone)]
pub struct FloatingTransform {
    pub content: CanvasBuffer,
    /// Top-left position of the original un-transformed content in canvas pixels.
    pub origin_x: f32,
    pub origin_y: f32,
    pub translate_x: f32,
    pub translate_y: f32,
    pub scale_x: f32,
    pub scale_y: f32,
    pub rotation_rad: f32,
    pub flip_x: bool,
    pub flip_y: bool,
}

impl FloatingTransform {
    /// Creates a floating transform centered on `origin_x, origin_y`.
    #[must_use]
    pub fn new(content: CanvasBuffer, origin_x: f32, origin_y: f32) -> Self {
        Self {
            content,
            origin_x,
            origin_y,
            translate_x: 0.0,
            translate_y: 0.0,
            scale_x: 1.0,
            scale_y: 1.0,
            rotation_rad: 0.0,
            flip_x: false,
            flip_y: false,
        }
    }

    /// Builds a floating transform from a canvas buffer's non-transparent bounding box.
    #[must_use]
    pub fn lift_from_buffer(
        buf: &mut CanvasBuffer,
        selection: Option<&SelectionMask>,
    ) -> Option<Self> {
        let bounds = match selection {
            Some(sel) => {
                let (content, min_x, min_y) = sel.copy_tight_from(buf)?;
                sel.clear_on(buf);
                return Some(Self::new(content, min_x as f32, min_y as f32));
            }
            None => buf.content_bounds()?,
        };
        let mut content = CanvasBuffer::new(bounds.width, bounds.height);
        for ly in 0..bounds.height {
            for lx in 0..bounds.width {
                if let Some(px) = buf.pixel(bounds.x + lx, bounds.y + ly) {
                    content.set_pixel_unchecked(lx, ly, px);
                    buf.set_pixel_unchecked(bounds.x + lx, bounds.y + ly, Rgba::TRANSPARENT);
                }
            }
        }
        Some(Self::new(content, bounds.x as f32, bounds.y as f32))
    }

    /// Center of the transformed bounding box in canvas coordinates.
    #[must_use]
    pub fn center(&self) -> (f32, f32) {
        (
            self.origin_x + self.content.width() as f32 * 0.5 + self.translate_x,
            self.origin_y + self.content.height() as f32 * 0.5 + self.translate_y,
        )
    }

    /// Half-extents `(half_w, half_h)` of the scaled box.
    #[must_use]
    pub fn half_extents(&self) -> (f32, f32) {
        (
            (self.content.width() as f32 * 0.5 * self.scale_x).abs(),
            (self.content.height() as f32 * 0.5 * self.scale_y).abs(),
        )
    }

    /// Returns the 4 rotated corner positions `[TL, TR, BR, BL]` in canvas coordinates.
    #[must_use]
    pub fn corners(&self) -> [(f32, f32); 4] {
        let (cx, cy) = self.center();
        let (hw, hh) = self.half_extents();
        let (sin_a, cos_a) = self.rotation_rad.sin_cos();
        let local = [(-hw, -hh), (hw, -hh), (hw, hh), (-hw, hh)];
        local.map(|(lx, ly)| (cx + lx * cos_a - ly * sin_a, cy + lx * sin_a + ly * cos_a))
    }

    /// Axis-aligned dirty bounding box on `canvas_w x canvas_h`.
    #[must_use]
    pub fn world_bounds(&self, canvas_w: u32, canvas_h: u32) -> Option<DirtyRect> {
        let pts = self.corners();
        let min_x = pts.iter().map(|p| p.0).fold(f32::INFINITY, f32::min);
        let max_x = pts.iter().map(|p| p.0).fold(f32::NEG_INFINITY, f32::max);
        let min_y = pts.iter().map(|p| p.1).fold(f32::INFINITY, f32::min);
        let max_y = pts.iter().map(|p| p.1).fold(f32::NEG_INFINITY, f32::max);
        DirtyRect::from_inclusive_bounds(
            min_x.floor() as i32 - 1,
            min_y.floor() as i32 - 1,
            max_x.ceil() as i32 + 1,
            max_y.ceil() as i32 + 1,
            canvas_w,
            canvas_h,
        )
    }

    /// Alpha-composites the transformed buffer onto `dst` using fast translation or bilinear sampling.
    pub fn render_into(&self, dst: &mut CanvasBuffer, opacity: f32) -> Option<DirtyRect> {
        let opacity = opacity.clamp(0.0, 1.0);
        if opacity <= 0.0 {
            return None;
        }

        let is_pure_translation = self.rotation_rad.abs() < 1e-5
            && (self.scale_x - 1.0).abs() < 1e-4
            && (self.scale_y - 1.0).abs() < 1e-4
            && !self.flip_x
            && !self.flip_y;

        if is_pure_translation {
            return self.render_translation_into(dst, opacity);
        }

        let bounds = self.world_bounds(dst.width(), dst.height())?;
        let (cx, cy) = self.center();
        let (sin_a, cos_a) = (-self.rotation_rad).sin_cos();
        let sw_u = self.content.width() as usize;
        let sh_u = self.content.height() as usize;
        let dw_u = dst.width() as usize;
        if sw_u == 0 || sh_u == 0 || dw_u == 0 {
            return None;
        }
        let src_w = sw_u as f32;
        let src_h = sh_u as f32;
        let inv_sx = if self.scale_x.abs() > 1e-4 {
            1.0 / self.scale_x
        } else {
            0.0
        };
        let inv_sy = if self.scale_y.abs() > 1e-4 {
            1.0 / self.scale_y
        } else {
            0.0
        };

        let du_base = cos_a * inv_sx;
        let dv_base = sin_a * inv_sy;
        let du_dx = if self.flip_x { -du_base } else { du_base };
        let dv_dx = if self.flip_y { -dv_base } else { dv_base };

        let src_bytes = self.content.as_bytes();
        let dst_bytes = dst.as_bytes_mut();
        let start_dx = (bounds.x as f32 + 0.5) - cx;

        for py in bounds.y..(bounds.y + bounds.height) {
            let dy = (py as f32 + 0.5) - cy;
            let rx0 = start_dx * cos_a - dy * sin_a;
            let ry0 = start_dx * sin_a + dy * cos_a;
            let mut u = rx0 * inv_sx + src_w * 0.5;
            let mut v = ry0 * inv_sy + src_h * 0.5;
            if self.flip_x {
                u = src_w - u;
            }
            if self.flip_y {
                v = src_h - v;
            }

            let dst_row_start = ((py as usize) * dw_u + (bounds.x as usize)) * 4;
            let dst_row_end = dst_row_start + (bounds.width as usize) * 4;
            let (dst_chunks, _) = dst_bytes[dst_row_start..dst_row_end].as_chunks_mut::<4>();

            for dst_px in dst_chunks {
                if u >= 0.0 && u < src_w && v >= 0.0 && v < src_h {
                    let sample = sample_bilinear_bytes(src_bytes, sw_u, sh_u, u, v);
                    if sample[3] > 0 {
                        blend_rgba_over(dst_px, sample, opacity);
                    }
                }
                u += du_dx;
                v += dv_dx;
            }
        }
        Some(bounds)
    }

    fn render_translation_into(&self, dst: &mut CanvasBuffer, opacity: f32) -> Option<DirtyRect> {
        let ox = (self.origin_x + self.translate_x).round() as i32;
        let oy = (self.origin_y + self.translate_y).round() as i32;
        let sw = self.content.width() as i32;
        let sh = self.content.height() as i32;
        let dw = dst.width() as i32;
        let dh = dst.height() as i32;
        let x0 = ox.max(0);
        let y0 = oy.max(0);
        let x1 = (ox + sw).min(dw);
        let y1 = (oy + sh).min(dh);
        if x1 <= x0 || y1 <= y0 {
            return None;
        }

        let sw_u = self.content.width() as usize;
        let dw_u = dst.width() as usize;
        let copy_w = (x1 - x0) as usize;
        let sx0 = (x0 - ox) as usize;
        let dx0 = x0 as usize;
        let fast_opaque = opacity >= 0.999;

        let src_bytes = self.content.as_bytes();
        let dst_bytes = dst.as_bytes_mut();

        for py in y0..y1 {
            let sy = (py - oy) as usize;
            let s_start = (sy * sw_u + sx0) * 4;
            let d_start = ((py as usize) * dw_u + dx0) * 4;
            let span = copy_w * 4;
            let (src_chunks, _) = src_bytes[s_start..s_start + span].as_chunks::<4>();
            let (dst_chunks, _) = dst_bytes[d_start..d_start + span].as_chunks_mut::<4>();

            for (d_px, s_px) in dst_chunks.iter_mut().zip(src_chunks.iter()) {
                if s_px[3] == 0 {
                    continue;
                }
                if fast_opaque && s_px[3] == 255 {
                    *d_px = *s_px;
                } else {
                    blend_rgba_over(d_px, *s_px, opacity);
                }
            }
        }

        DirtyRect::from_inclusive_bounds(x0, y0, x1 - 1, y1 - 1, dst.width(), dst.height())
    }
}

#[inline]
fn sample_bilinear_bytes(bytes: &[u8], w: usize, h: usize, x: f32, y: f32) -> [u8; 4] {
    let sx = (x - 0.5).clamp(0.0, (w - 1) as f32);
    let sy = (y - 0.5).clamp(0.0, (h - 1) as f32);
    let x0 = sx.floor() as usize;
    let y0 = sy.floor() as usize;
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    let tx = sx - x0 as f32;
    let ty = sy - y0 as f32;

    let row0 = y0 * w;
    let row1 = y1 * w;
    let i00 = (row0 + x0) * 4;
    let i10 = (row0 + x1) * 4;
    let i01 = (row1 + x0) * 4;
    let i11 = (row1 + x1) * 4;

    let w00 = (1.0 - tx) * (1.0 - ty);
    let w10 = tx * (1.0 - ty);
    let w01 = (1.0 - tx) * ty;
    let w11 = tx * ty;

    let mut out = [0u8; 4];
    for c in 0..4 {
        let v = f32::from(bytes[i00 + c]) * w00
            + f32::from(bytes[i10 + c]) * w10
            + f32::from(bytes[i01 + c]) * w01
            + f32::from(bytes[i11 + c]) * w11;
        out[c] = v.round().clamp(0.0, 255.0) as u8;
    }
    out
}

#[inline]
fn blend_rgba_over(dst: &mut [u8; 4], src: [u8; 4], opacity: f32) {
    let src_a = (f32::from(src[3]) / 255.0) * opacity;
    if src_a <= 0.0 {
        return;
    }
    let dst_a = f32::from(dst[3]) / 255.0;
    let out_a = src_a + dst_a * (1.0 - src_a);
    if out_a <= 0.0 {
        *dst = [0; 4];
        return;
    }
    let inv_out = 1.0 / out_a;
    let dst_term = dst_a * (1.0 - src_a);
    for c in 0..3 {
        let premul = f32::from(src[c]) * src_a + f32::from(dst[c]) * dst_term;
        dst[c] = (premul * inv_out).round().clamp(0.0, 255.0) as u8;
    }
    dst[3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn polygon_lasso_selects_interior_only() {
        let poly = [(4.0, 4.0), (12.0, 4.0), (12.0, 12.0), (4.0, 12.0)];
        let sel = SelectionMask::from_polygon(&poly, 16, 16).expect("valid polygon");
        assert!(sel.contains(8, 8));
        assert!(!sel.contains(1, 1));
    }

    #[test]
    fn floating_transform_moves_and_renders_pixels() {
        let mut buf = CanvasBuffer::new(20, 20);
        for y in 2..6 {
            for x in 2..6 {
                buf.set_pixel_unchecked(x, y, Rgba::new(255, 0, 0, 255));
            }
        }
        let mut xform = FloatingTransform::lift_from_buffer(&mut buf, None).expect("lifted");
        assert_eq!(buf.pixel(3, 3).unwrap().a, 0);
        xform.translate_x = 6.0;
        xform.translate_y = 6.0;
        xform.render_into(&mut buf, 1.0);
        let moved = buf.pixel(9, 9).unwrap();
        assert_eq!(moved.r, 255);
        assert!(moved.a > 200);
    }

    #[test]
    fn rect_selection_extracts_four_boundary_edges() {
        let sel = SelectionMask::from_rect(2, 2, 6, 6, 12, 12).expect("rect sel");
        let segs = sel.boundary_segments();
        assert_eq!(segs.len(), 4);
    }

    #[test]
    fn copy_tight_from_trims_empty_padding() {
        let mut buf = CanvasBuffer::new(32, 32);
        buf.set_pixel_unchecked(10, 12, Rgba::new(0, 120, 255, 255));
        buf.set_pixel_unchecked(14, 15, Rgba::new(255, 80, 0, 255));
        let sel = SelectionMask::from_rect(0, 0, 31, 31, 32, 32).expect("full sel");
        let (tight, ox, oy) = sel.copy_tight_from(&buf).expect("tight crop");
        assert_eq!((ox, oy), (10, 12));
        assert_eq!((tight.width(), tight.height()), (5, 4));
        assert_eq!(tight.pixel(0, 0).unwrap().b, 255);
        assert_eq!(tight.pixel(4, 3).unwrap().r, 255);
    }
}
