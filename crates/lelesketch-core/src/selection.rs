//! Selection masks (rectangular, lasso, magic wand, alpha, feather/grow/invert)
//! and non-destructive floating transforms (affine + 4-corner perspective).

use std::collections::VecDeque;

use crate::canvas::{CanvasBuffer, DirtyRect, Rgba};

/// Pixel-level selection mask aligned to canvas dimensions (`0..=255` coverage).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectionMask {
    pub width: u32,
    pub height: u32,
    pub bounds: DirtyRect,
    mask: Vec<u8>,
}

impl SelectionMask {
    fn from_mask_vec(width: u32, height: u32, mask: Vec<u8>) -> Option<Self> {
        if width == 0 || height == 0 || mask.len() != (width as usize) * (height as usize) {
            return None;
        }
        let mut min_x = u32::MAX;
        let mut min_y = u32::MAX;
        let mut max_x = 0u32;
        let mut max_y = 0u32;
        let w = width as usize;
        for py in 0..height {
            let row_start = (py as usize) * w;
            for px in 0..width {
                if mask[row_start + px as usize] > 0 {
                    min_x = min_x.min(px);
                    min_y = min_y.min(py);
                    max_x = max_x.max(px);
                    max_y = max_y.max(py);
                }
            }
        }
        if min_x > max_x || min_y > max_y {
            return None;
        }
        Some(Self {
            width,
            height,
            bounds: DirtyRect {
                x: min_x,
                y: min_y,
                width: max_x - min_x + 1,
                height: max_y - min_y + 1,
            },
            mask,
        })
    }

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
        let mut mask = vec![0u8; (canvas_w as usize) * (canvas_h as usize)];
        for py in bounds.y..(bounds.y + bounds.height) {
            let row_start = (py as usize) * (canvas_w as usize);
            let start = row_start + bounds.x as usize;
            let end = start + bounds.width as usize;
            mask[start..end].fill(255);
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

        let mut mask = vec![0u8; (canvas_w as usize) * (canvas_h as usize)];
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
                    mask[row_start + px as usize] = 255;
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

    /// Selects pixels matching the color at `(start_x, start_y)` within `tolerance`.
    #[must_use]
    pub fn from_magic_wand(
        src: &CanvasBuffer,
        start_x: u32,
        start_y: u32,
        tolerance: u8,
        contiguous: bool,
    ) -> Option<Self> {
        let target = src.pixel(start_x, start_y)?;
        let w = src.width();
        let h = src.height();
        let wu = w as usize;
        let hu = h as usize;
        let mut mask = vec![0u8; wu * hu];

        if contiguous {
            let mut queue = VecDeque::new();
            let start_idx = (start_y as usize) * wu + (start_x as usize);
            mask[start_idx] = 255;
            queue.push_back((start_x, start_y));

            while let Some((x, y)) = queue.pop_front() {
                let neighbors = [
                    x.checked_sub(1).map(|nx| (nx, y)),
                    (x + 1 < w).then_some((x + 1, y)),
                    y.checked_sub(1).map(|ny| (x, ny)),
                    (y + 1 < h).then_some((x, y + 1)),
                ];
                for (nx, ny) in neighbors.into_iter().flatten() {
                    let idx = (ny as usize) * wu + (nx as usize);
                    if mask[idx] != 0 {
                        continue;
                    }
                    if let Some(px) = src.pixel(nx, ny)
                        && px.within_tolerance(target, tolerance)
                    {
                        mask[idx] = 255;
                        queue.push_back((nx, ny));
                    }
                }
            }
        } else {
            let bytes = src.as_bytes();
            let (chunks, _) = bytes.as_chunks::<4>();
            for (dst_a, px) in mask.iter_mut().zip(chunks.iter()) {
                let rgba = Rgba::new(px[0], px[1], px[2], px[3]);
                if rgba.within_tolerance(target, tolerance) {
                    *dst_a = 255;
                }
            }
        }

        Self::from_mask_vec(w, h, mask)
    }

    /// Builds a selection directly from non-transparent pixels (`alpha > threshold`) in `src`.
    #[must_use]
    pub fn from_alpha(src: &CanvasBuffer, threshold: u8) -> Option<Self> {
        let w = src.width();
        let h = src.height();
        let mut mask = vec![0u8; (w as usize) * (h as usize)];
        let (chunks, _) = src.as_bytes().as_chunks::<4>();
        for (dst_a, px) in mask.iter_mut().zip(chunks.iter()) {
            if px[3] > threshold {
                *dst_a = px[3];
            }
        }
        Self::from_mask_vec(w, h, mask)
    }

    /// Returns a new selection with every pixel's coverage inverted (`255 - a`).
    #[must_use]
    pub fn inverted(&self) -> Option<Self> {
        let mask: Vec<u8> = self.mask.iter().map(|&a| 255 - a).collect();
        Self::from_mask_vec(self.width, self.height, mask)
    }

    /// Grows (`delta_px > 0`) or shrinks (`delta_px < 0`) the selection cleanly using octagon distances.
    #[must_use]
    pub fn resized(&self, delta_px: i32) -> Option<Self> {
        if delta_px == 0 {
            return Some(self.clone());
        }
        let w = self.width as usize;
        let h = self.height as usize;
        let steps = delta_px.unsigned_abs().clamp(1, 64);
        let max_dist = steps * 2;
        let mut dist = vec![u16::MAX; w * h];
        let mut queue = VecDeque::new();
        let mut out = self.mask.clone();

        if delta_px > 0 {
            // Seed boundary pixels that have alpha > 0 and touch at least one zero neighbor.
            for py in self.bounds.y..(self.bounds.y + self.bounds.height) {
                let y = py as usize;
                for px in self.bounds.x..(self.bounds.x + self.bounds.width) {
                    let x = px as usize;
                    let idx = y * w + x;
                    if out[idx] == 0 {
                        continue;
                    }
                    let has_zero_neighbor = (x > 0 && out[idx - 1] == 0)
                        || (x + 1 < w && out[idx + 1] == 0)
                        || (y > 0 && out[idx - w] == 0)
                        || (y + 1 < h && out[idx + w] == 0);
                    if has_zero_neighbor {
                        dist[idx] = 0;
                        queue.push_back((x, y, out[idx]));
                    }
                }
            }
            while let Some((x, y, src_a)) = queue.pop_front() {
                let d0 = dist[y * w + x];
                for (dx, dy, cost) in [
                    (-1_i32, 0_i32, 2_u16),
                    (1, 0, 2),
                    (0, -1, 2),
                    (0, 1, 2),
                    (-1, -1, 3),
                    (1, -1, 3),
                    (-1, 1, 3),
                    (1, 1, 3),
                ] {
                    let nx = x as i32 + dx;
                    let ny = y as i32 + dy;
                    if nx < 0 || ny < 0 || nx >= w as i32 || ny >= h as i32 {
                        continue;
                    }
                    let nd = d0 + cost;
                    if nd > max_dist as u16 {
                        continue;
                    }
                    let nidx = (ny as usize) * w + (nx as usize);
                    if self.mask[nidx] == 0 && nd < dist[nidx] {
                        dist[nidx] = nd;
                        out[nidx] = out[nidx].max(src_a);
                        queue.push_back((nx as usize, ny as usize, src_a));
                    }
                }
            }
        } else {
            // Seed exterior zero pixels adjacent to selection + canvas border touching selection.
            for py in self.bounds.y..(self.bounds.y + self.bounds.height) {
                let y = py as usize;
                for px in self.bounds.x..(self.bounds.x + self.bounds.width) {
                    let x = px as usize;
                    let idx = y * w + x;
                    if self.mask[idx] == 0 {
                        continue;
                    }
                    let touches_zero = (x > 0 && self.mask[idx - 1] == 0)
                        || (x + 1 < w && self.mask[idx + 1] == 0)
                        || (y > 0 && self.mask[idx - w] == 0)
                        || (y + 1 < h && self.mask[idx + w] == 0);
                    if touches_zero {
                        dist[idx] = 2;
                        out[idx] = 0;
                        if max_dist > 2 {
                            queue.push_back((x, y, 0));
                        }
                    }
                }
            }
            while let Some((x, y, _)) = queue.pop_front() {
                let d0 = dist[y * w + x];
                for (dx, dy, cost) in [
                    (-1_i32, 0_i32, 2_u16),
                    (1, 0, 2),
                    (0, -1, 2),
                    (0, 1, 2),
                    (-1, -1, 3),
                    (1, -1, 3),
                    (-1, 1, 3),
                    (1, 1, 3),
                ] {
                    let nx = x as i32 + dx;
                    let ny = y as i32 + dy;
                    if nx < 0 || ny < 0 || nx >= w as i32 || ny >= h as i32 {
                        continue;
                    }
                    let nd = d0 + cost;
                    if nd > max_dist as u16 {
                        continue;
                    }
                    let nidx = (ny as usize) * w + (nx as usize);
                    if self.mask[nidx] > 0 && nd < dist[nidx] {
                        dist[nidx] = nd;
                        out[nidx] = 0;
                        queue.push_back((nx as usize, ny as usize, 0));
                    }
                }
            }
        }

        Self::from_mask_vec(self.width, self.height, out)
    }

    /// Feathers (softens) selection edges by `radius` pixels using two separable box passes.
    #[must_use]
    pub fn feathered(&self, radius: f32) -> Option<Self> {
        let r = radius.round().clamp(0.0, 48.0) as i32;
        if r <= 0 {
            return Some(self.clone());
        }
        let w = self.width as i32;
        let h = self.height as i32;
        let pad = r * 2 + 1;
        let bx0 = (self.bounds.x as i32 - pad).max(0);
        let by0 = (self.bounds.y as i32 - pad).max(0);
        let bx1 = (self.bounds.x as i32 + self.bounds.width as i32 + pad).min(w);
        let by1 = (self.bounds.y as i32 + self.bounds.height as i32 + pad).min(h);
        let bw = (bx1 - bx0).max(0) as usize;
        let bh = (by1 - by0).max(0) as usize;
        if bw == 0 || bh == 0 {
            return None;
        }

        let mut work = vec![0.0_f32; bw * bh];
        for ly in 0..bh {
            let gy = (by0 + ly as i32) as usize;
            let g_row = gy * (w as usize);
            let w_row = ly * bw;
            for lx in 0..bw {
                let gx = (bx0 + lx as i32) as usize;
                work[w_row + lx] = f32::from(self.mask[g_row + gx]);
            }
        }

        let mut tmp = vec![0.0_f32; bw * bh];
        let win = (2 * r + 1) as f32;
        let inv_win = 1.0 / win;
        for _ in 0..2 {
            // Horizontal box blur pass
            for ly in 0..bh {
                let row = ly * bw;
                let mut acc = 0.0_f32;
                for kx in -r..=r {
                    let sx = kx.clamp(0, bw as i32 - 1) as usize;
                    acc += work[row + sx];
                }
                for lx in 0..bw {
                    tmp[row + lx] = acc * inv_win;
                    let rem_x = (lx as i32 - r).clamp(0, bw as i32 - 1) as usize;
                    let add_x = (lx as i32 + r + 1).clamp(0, bw as i32 - 1) as usize;
                    acc += work[row + add_x] - work[row + rem_x];
                }
            }
            // Vertical box blur pass
            for lx in 0..bw {
                let mut acc = 0.0_f32;
                for ky in -r..=r {
                    let sy = ky.clamp(0, bh as i32 - 1) as usize;
                    acc += tmp[sy * bw + lx];
                }
                for ly in 0..bh {
                    work[ly * bw + lx] = acc * inv_win;
                    let rem_y = (ly as i32 - r).clamp(0, bh as i32 - 1) as usize;
                    let add_y = (ly as i32 + r + 1).clamp(0, bh as i32 - 1) as usize;
                    acc += tmp[add_y * bw + lx] - tmp[rem_y * bw + lx];
                }
            }
        }

        let mut out = self.mask.clone();
        for ly in 0..bh {
            let gy = (by0 + ly as i32) as usize;
            let g_row = gy * (w as usize);
            let w_row = ly * bw;
            for lx in 0..bw {
                let gx = (bx0 + lx as i32) as usize;
                out[g_row + gx] = work[w_row + lx].round().clamp(0.0, 255.0) as u8;
            }
        }

        Self::from_mask_vec(self.width, self.height, out)
    }

    #[must_use]
    pub fn alpha_at(&self, x: u32, y: u32) -> u8 {
        if x >= self.width || y >= self.height {
            return 0;
        }
        self.mask[(y as usize) * (self.width as usize) + (x as usize)]
    }

    #[must_use]
    pub fn contains(&self, x: u32, y: u32) -> bool {
        self.alpha_at(x, y) > 0
    }

    #[inline]
    fn outline_contains(&self, x: u32, y: u32) -> bool {
        self.alpha_at(x, y) >= 128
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
                let above = y > 0 && self.outline_contains(x, y - 1);
                let below = y < self.height && self.outline_contains(x, y);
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
                let left = x > 0 && self.outline_contains(x - 1, y);
                let right = x < self.width && self.outline_contains(x, y);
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
                if self.mask[m_idx] > 0 && src_bytes[m_idx * 4 + 3] > 0 {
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
                let ma = self.mask[m_idx];
                if ma > 0 {
                    let s_i = m_idx * 4;
                    let src_a = src_bytes[s_i + 3];
                    if src_a > 0 {
                        let d_i = (out_row_off + lx as usize) * 4;
                        out_bytes[d_i..d_i + 3].copy_from_slice(&src_bytes[s_i..s_i + 3]);
                        out_bytes[d_i + 3] = if ma == 255 {
                            src_a
                        } else {
                            ((u16::from(src_a) * u16::from(ma) + 127) / 255) as u8
                        };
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
                let ma = self.alpha_at(sx, sy);
                if ma > 0
                    && let Some(px) = src.pixel(sx, sy)
                    && px.a > 0
                {
                    let eff_a = if ma == 255 {
                        px.a
                    } else {
                        ((u16::from(px.a) * u16::from(ma) + 127) / 255) as u8
                    };
                    out.set_pixel_unchecked(lx, ly, Rgba::new(px.r, px.g, px.b, eff_a));
                    has_any = true;
                }
            }
        }
        has_any.then_some(out)
    }

    /// Clears selected pixels on `buf` (attenuating by inverse mask coverage) and returns `self.bounds`.
    pub fn clear_on(&self, buf: &mut CanvasBuffer) -> Option<DirtyRect> {
        if buf.width() != self.width || buf.height() != self.height {
            return None;
        }
        for ly in 0..self.bounds.height {
            let sy = self.bounds.y + ly;
            for lx in 0..self.bounds.width {
                let sx = self.bounds.x + lx;
                let ma = self.alpha_at(sx, sy);
                if ma == 255 {
                    buf.set_pixel_unchecked(sx, sy, Rgba::TRANSPARENT);
                } else if ma > 0
                    && let Some(px) = buf.pixel(sx, sy)
                    && px.a > 0
                {
                    let keep = ((u16::from(px.a) * u16::from(255 - ma) + 127) / 255) as u8;
                    if keep == 0 {
                        buf.set_pixel_unchecked(sx, sy, Rgba::TRANSPARENT);
                    } else {
                        buf.set_pixel_unchecked(sx, sy, Rgba::new(px.r, px.g, px.b, keep));
                    }
                }
            }
        }
        Some(self.bounds)
    }
}

/// Interactive floating transform state (move, scale, rotate, flip H/V, 4-corner perspective) before commit.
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
    /// Independent corner offsets `[TL, TR, BR, BL]` in canvas pixels for free/perspective warp.
    pub corner_offsets: [(f32, f32); 4],
}

impl FloatingTransform {
    /// Creates a floating transform anchored at `origin_x, origin_y`.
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
            corner_offsets: [(0.0, 0.0); 4],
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

    /// Center of the affine bounding box in canvas coordinates.
    #[must_use]
    pub fn center(&self) -> (f32, f32) {
        (
            self.origin_x + self.content.width() as f32 * 0.5 + self.translate_x,
            self.origin_y + self.content.height() as f32 * 0.5 + self.translate_y,
        )
    }

    /// Half-extents `(half_w, half_h)` of the scaled affine box.
    #[must_use]
    pub fn half_extents(&self) -> (f32, f32) {
        (
            (self.content.width() as f32 * 0.5 * self.scale_x).abs(),
            (self.content.height() as f32 * 0.5 * self.scale_y).abs(),
        )
    }

    /// Returns whether any independent corner perspective warp offset is active.
    #[must_use]
    pub fn has_perspective(&self) -> bool {
        self.corner_offsets
            .iter()
            .any(|&(dx, dy)| dx.abs() > 1e-3 || dy.abs() > 1e-3)
    }

    /// Returns the 4 affine corner positions `[TL, TR, BR, BL]` without corner perspective offsets.
    #[must_use]
    pub fn affine_corners(&self) -> [(f32, f32); 4] {
        let (cx, cy) = self.center();
        let (hw, hh) = self.half_extents();
        let (sin_a, cos_a) = self.rotation_rad.sin_cos();
        let local = [(-hw, -hh), (hw, -hh), (hw, hh), (-hw, hh)];
        local.map(|(lx, ly)| (cx + lx * cos_a - ly * sin_a, cy + lx * sin_a + ly * cos_a))
    }

    /// Returns the 4 transformed corner positions `[TL, TR, BR, BL]` in canvas coordinates.
    #[must_use]
    pub fn corners(&self) -> [(f32, f32); 4] {
        let base = self.affine_corners();
        [
            (
                base[0].0 + self.corner_offsets[0].0,
                base[0].1 + self.corner_offsets[0].1,
            ),
            (
                base[1].0 + self.corner_offsets[1].0,
                base[1].1 + self.corner_offsets[1].1,
            ),
            (
                base[2].0 + self.corner_offsets[2].0,
                base[2].1 + self.corner_offsets[2].1,
            ),
            (
                base[3].0 + self.corner_offsets[3].0,
                base[3].1 + self.corner_offsets[3].1,
            ),
        ]
    }

    /// Generates `(canvas_pos, uv)` mesh vertices on a `(cols+1) * (rows+1)` grid for GPU preview.
    #[must_use]
    pub fn gpu_mesh_vertices(&self, cols: usize, rows: usize) -> Vec<((f32, f32), (f32, f32))> {
        let corners = self.corners();
        let cols = cols.max(1);
        let rows = rows.max(1);
        let mut verts = Vec::with_capacity((cols + 1) * (rows + 1));

        let map_uv = |u: f32, v: f32| -> (f32, f32) {
            (
                if self.flip_x { 1.0 - u } else { u },
                if self.flip_y { 1.0 - v } else { v },
            )
        };

        if let Some(h) = self
            .has_perspective()
            .then(|| Homography::from_unit_square(corners))
            .flatten()
        {
            for r in 0..=rows {
                let v = r as f32 / rows as f32;
                for c in 0..=cols {
                    let u = c as f32 / cols as f32;
                    verts.push((h.apply(u, v), map_uv(u, v)));
                }
            }
            return verts;
        }

        // Affine bilinear interpolation across the 4 corners
        for r in 0..=rows {
            let v = r as f32 / rows as f32;
            let left = (
                corners[0].0 + (corners[3].0 - corners[0].0) * v,
                corners[0].1 + (corners[3].1 - corners[0].1) * v,
            );
            let right = (
                corners[1].0 + (corners[2].0 - corners[1].0) * v,
                corners[1].1 + (corners[2].1 - corners[1].1) * v,
            );
            for c in 0..=cols {
                let u = c as f32 / cols as f32;
                let pos = (
                    left.0 + (right.0 - left.0) * u,
                    left.1 + (right.1 - left.1) * u,
                );
                verts.push((pos, map_uv(u, v)));
            }
        }
        verts
    }

    /// Axis-aligned dirty bounding box on `canvas_w x canvas_h`.
    #[must_use]
    pub fn world_bounds(&self, canvas_w: u32, canvas_h: u32) -> Option<DirtyRect> {
        let corners = self.corners();
        let min_x = corners
            .iter()
            .map(|c| c.0)
            .fold(f32::INFINITY, f32::min)
            .floor() as i32
            - 1;
        let max_x = corners
            .iter()
            .map(|c| c.0)
            .fold(f32::NEG_INFINITY, f32::max)
            .ceil() as i32
            + 1;
        let min_y = corners
            .iter()
            .map(|c| c.1)
            .fold(f32::INFINITY, f32::min)
            .floor() as i32
            - 1;
        let max_y = corners
            .iter()
            .map(|c| c.1)
            .fold(f32::NEG_INFINITY, f32::max)
            .ceil() as i32
            + 1;
        DirtyRect::from_inclusive_bounds(min_x, min_y, max_x, max_y, canvas_w, canvas_h)
    }

    /// Composites the floating transformed buffer into `dst` (pure translation fast path + bilinear/homography).
    pub fn render_into(&self, dst: &mut CanvasBuffer, opacity: f32) -> Option<DirtyRect> {
        let opacity = opacity.clamp(0.0, 1.0);
        if opacity <= 0.0 {
            return None;
        }
        let has_persp = self.has_perspective();
        let is_pure_translation = !has_persp
            && (self.scale_x - 1.0).abs() < 1e-4
            && (self.scale_y - 1.0).abs() < 1e-4
            && self.rotation_rad.abs() < 1e-4
            && !self.flip_x
            && !self.flip_y;

        if is_pure_translation {
            return self.render_translation_into(dst, opacity);
        }

        if has_persp {
            return self.render_perspective_into(dst, opacity);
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

    fn render_perspective_into(&self, dst: &mut CanvasBuffer, opacity: f32) -> Option<DirtyRect> {
        let bounds = self.world_bounds(dst.width(), dst.height())?;
        let corners = self.corners();
        let hom = Homography::from_unit_square(corners)?;
        let inv = hom.inverse()?;
        let sw_u = self.content.width() as usize;
        let sh_u = self.content.height() as usize;
        let dw_u = dst.width() as usize;
        if sw_u == 0 || sh_u == 0 || dw_u == 0 {
            return None;
        }
        let src_w = sw_u as f32;
        let src_h = sh_u as f32;
        let src_bytes = self.content.as_bytes();
        let dst_bytes = dst.as_bytes_mut();

        for py in bounds.y..(bounds.y + bounds.height) {
            let cy = py as f32 + 0.5;
            let dst_row_start = ((py as usize) * dw_u + (bounds.x as usize)) * 4;
            let dst_row_end = dst_row_start + (bounds.width as usize) * 4;
            let (dst_chunks, _) = dst_bytes[dst_row_start..dst_row_end].as_chunks_mut::<4>();

            for (lx, dst_px) in dst_chunks.iter_mut().enumerate() {
                let cx = (bounds.x + lx as u32) as f32 + 0.5;
                if let Some((u_norm, v_norm)) = inv.try_apply(cx, cy)
                    && (0.0..=1.0).contains(&u_norm)
                    && (0.0..=1.0).contains(&v_norm)
                {
                    let u = if self.flip_x {
                        (1.0 - u_norm) * src_w
                    } else {
                        u_norm * src_w
                    };
                    let v = if self.flip_y {
                        (1.0 - v_norm) * src_h
                    } else {
                        v_norm * src_h
                    };
                    let sample = sample_bilinear_bytes(src_bytes, sw_u, sh_u, u, v);
                    if sample[3] > 0 {
                        blend_rgba_over(dst_px, sample, opacity);
                    }
                }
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

/// 3x3 planar projective homography matrix `[a, b, c; d, e, f; g, h, i]`.
#[derive(Debug, Clone, Copy)]
struct Homography {
    m: [f32; 9],
}

impl Homography {
    fn from_unit_square(corners: [(f32, f32); 4]) -> Option<Self> {
        let [(x0, y0), (x1, y1), (x2, y2), (x3, y3)] = corners;
        let dx1 = x1 - x2;
        let dy1 = y1 - y2;
        let dx2 = x3 - x2;
        let dy2 = y3 - y2;
        let det = dx1 * dy2 - dx2 * dy1;
        if det.abs() < 1e-6 {
            return None;
        }
        let sx = x0 - x1 + x2 - x3;
        let sy = y0 - y1 + y2 - y3;
        let g = (sx * dy2 - sy * dx2) / det;
        let h = (dx1 * sy - dy1 * sx) / det;
        let a = x1 - x0 + g * x1;
        let b = x3 - x0 + h * x3;
        let c = x0;
        let d = y1 - y0 + g * y1;
        let e = y3 - y0 + h * y3;
        let f = y0;
        Some(Self {
            m: [a, b, c, d, e, f, g, h, 1.0],
        })
    }

    #[inline]
    fn apply(self, u: f32, v: f32) -> (f32, f32) {
        let [a, b, c, d, e, f, g, h, i] = self.m;
        let w = g * u + h * v + i;
        if w.abs() < 1e-6 {
            (c, f)
        } else {
            ((a * u + b * v + c) / w, (d * u + e * v + f) / w)
        }
    }

    #[inline]
    fn try_apply(self, u: f32, v: f32) -> Option<(f32, f32)> {
        let [a, b, c, d, e, f, g, h, i] = self.m;
        let w = g * u + h * v + i;
        if w.abs() < 1e-6 {
            None
        } else {
            Some(((a * u + b * v + c) / w, (d * u + e * v + f) / w))
        }
    }

    fn inverse(self) -> Option<Self> {
        let [a, b, c, d, e, f, g, h, i] = self.m;
        let a_i = e * i - f * h;
        let b_i = c * h - b * i;
        let c_i = b * f - c * e;
        let d_i = f * g - d * i;
        let e_i = a * i - c * g;
        let f_i = c * d - a * f;
        let g_i = d * h - e * g;
        let h_i = b * g - a * h;
        let i_i = a * e - b * d;
        let det = a * a_i + b * d_i + c * g_i;
        if det.abs() < 1e-7 {
            return None;
        }
        Some(Self {
            m: [a_i, b_i, c_i, d_i, e_i, f_i, g_i, h_i, i_i],
        })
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

    #[test]
    fn magic_wand_invert_grow_feather_and_alpha_work() {
        let mut buf = CanvasBuffer::new(24, 24);
        for y in 6..12 {
            for x in 6..12 {
                buf.set_pixel_unchecked(x, y, Rgba::new(20, 140, 240, 255));
            }
        }
        buf.set_pixel_unchecked(18, 18, Rgba::new(20, 140, 240, 255));

        let contig = SelectionMask::from_magic_wand(&buf, 8, 8, 10, true).expect("wand contig");
        assert!(contig.contains(7, 7));
        assert!(!contig.contains(18, 18));

        let global = SelectionMask::from_magic_wand(&buf, 8, 8, 10, false).expect("wand global");
        assert!(global.contains(18, 18));

        let inv = contig.inverted().expect("inverted");
        assert!(!inv.contains(8, 8));
        assert!(inv.contains(0, 0));

        let grown = contig.resized(2).expect("grown");
        assert!(grown.contains(4, 8));
        let shrunk = contig.resized(-1).expect("shrunk");
        assert!(!shrunk.contains(6, 6));
        assert!(shrunk.contains(8, 8));

        let soft = contig.feathered(2.0).expect("feathered");
        assert!(soft.alpha_at(5, 8) > 0 && soft.alpha_at(5, 8) < 255);

        let from_a = SelectionMask::from_alpha(&buf, 0).expect("alpha sel");
        assert!(from_a.contains(8, 8));
        assert!(from_a.contains(18, 18));
        assert!(!from_a.contains(1, 1));
    }

    #[test]
    fn perspective_transform_warps_and_generates_mesh_vertices() {
        let mut src = CanvasBuffer::new(10, 10);
        for y in 0..10 {
            for x in 0..10 {
                src.set_pixel_unchecked(x, y, Rgba::new(0, 220, 120, 255));
            }
        }
        let mut xform = FloatingTransform::new(src, 10.0, 10.0);
        xform.corner_offsets = [(2.0, 2.0), (-2.0, 2.0), (4.0, 0.0), (-4.0, 0.0)];
        assert!(xform.has_perspective());

        let verts = xform.gpu_mesh_vertices(8, 8);
        assert_eq!(verts.len(), 81);
        assert!((verts[0].0.0 - 12.0).abs() < 0.01);

        let mut dst = CanvasBuffer::new(32, 32);
        xform.render_into(&mut dst, 1.0);
        assert!(dst.pixel(15, 16).unwrap().a > 200);
    }
}
