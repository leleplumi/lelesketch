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
                let content = sel.copy_from(buf)?;
                sel.clear_on(buf);
                return Some(Self::new(content, sel.bounds.x as f32, sel.bounds.y as f32));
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

    /// Alpha-composites the transformed buffer onto `dst` using bilinear sampling.
    pub fn render_into(&self, dst: &mut CanvasBuffer, opacity: f32) -> Option<DirtyRect> {
        let bounds = self.world_bounds(dst.width(), dst.height())?;
        let (cx, cy) = self.center();
        let (sin_a, cos_a) = (-self.rotation_rad).sin_cos();
        let src_w = self.content.width() as f32;
        let src_h = self.content.height() as f32;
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

        for py in bounds.y..(bounds.y + bounds.height) {
            let dy = (py as f32 + 0.5) - cy;
            for px in bounds.x..(bounds.x + bounds.width) {
                let dx = (px as f32 + 0.5) - cx;
                let rx = dx * cos_a - dy * sin_a;
                let ry = dx * sin_a + dy * cos_a;
                let mut u = rx * inv_sx + src_w * 0.5;
                let mut v = ry * inv_sy + src_h * 0.5;
                if self.flip_x {
                    u = src_w - u;
                }
                if self.flip_y {
                    v = src_h - v;
                }
                if u >= 0.0 && u < src_w && v >= 0.0 && v < src_h {
                    let sample = self.content.sample_bilinear(u, v);
                    if sample.a > 0 {
                        dst.blend_pixel_at(px, py, sample, opacity);
                    }
                }
            }
        }
        Some(bounds)
    }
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
}
