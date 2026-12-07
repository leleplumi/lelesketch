//! Raster RGBA pixel buffer, dirty-region tracking, flood fill, and brush primitives.

use std::collections::VecDeque;

/// Straight-alpha RGBA8 color.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba {
    pub const TRANSPARENT: Self = Self::new(0, 0, 0, 0);
    pub const WHITE: Self = Self::new(255, 255, 255, 255);
    pub const BLACK: Self = Self::new(24, 24, 28, 255);

    #[must_use]
    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    #[must_use]
    pub fn within_tolerance(self, other: Self, tolerance: u8) -> bool {
        let tol = i16::from(tolerance);
        (i16::from(self.r) - i16::from(other.r)).abs() <= tol
            && (i16::from(self.g) - i16::from(other.g)).abs() <= tol
            && (i16::from(self.b) - i16::from(other.b)).abs() <= tol
            && (i16::from(self.a) - i16::from(other.a)).abs() <= tol
    }
}

/// Non-empty rectangular pixel region inside a canvas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DirtyRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl DirtyRect {
    /// Creates a dirty rect from inclusive bounds `[x0..=x1, y0..=y1]`, clamped to `max_w x max_h`.
    #[must_use]
    pub fn from_inclusive_bounds(
        x0: i32,
        y0: i32,
        x1: i32,
        y1: i32,
        max_w: u32,
        max_h: u32,
    ) -> Option<Self> {
        if max_w == 0 || max_h == 0 {
            return None;
        }
        let cx0 = x0.clamp(0, max_w as i32 - 1) as u32;
        let cy0 = y0.clamp(0, max_h as i32 - 1) as u32;
        let cx1 = x1.clamp(0, max_w as i32 - 1) as u32;
        let cy1 = y1.clamp(0, max_h as i32 - 1) as u32;
        if cx1 < cx0 || cy1 < cy0 {
            return None;
        }
        Some(Self {
            x: cx0,
            y: cy0,
            width: cx1 - cx0 + 1,
            height: cy1 - cy0 + 1,
        })
    }

    /// Returns the bounding box containing both `self` and `other`.
    #[must_use]
    pub fn union(self, other: Self) -> Self {
        let x0 = self.x.min(other.x);
        let y0 = self.y.min(other.y);
        let x1 = (self.x + self.width).max(other.x + other.width);
        let y1 = (self.y + self.height).max(other.y + other.height);
        Self {
            x: x0,
            y: y0,
            width: x1 - x0,
            height: y1 - y0,
        }
    }
}

/// Painting mode applied by dabs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BrushMode {
    #[default]
    Brush,
    Eraser,
}

/// Built-in brush presets inspired by sketching & animation workflows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrushPreset {
    Pencil,
    InkPen,
    SoftAirbrush,
    Marker,
}

impl BrushPreset {
    pub const ALL: [Self; 4] = [Self::Pencil, Self::InkPen, Self::SoftAirbrush, Self::Marker];

    pub fn apply(self, brush: &mut BrushSettings) {
        brush.mode = BrushMode::Brush;
        match self {
            Self::Pencil => {
                brush.size = 4.0;
                brush.opacity = 0.85;
                brush.hardness = 0.65;
            }
            Self::InkPen => {
                brush.size = 6.0;
                brush.opacity = 1.0;
                brush.hardness = 0.95;
            }
            Self::SoftAirbrush => {
                brush.size = 28.0;
                brush.opacity = 0.35;
                brush.hardness = 0.10;
            }
            Self::Marker => {
                brush.size = 16.0;
                brush.opacity = 0.60;
                brush.hardness = 0.85;
            }
        }
    }
}

/// Parameters controlling raster brush dabs and stroke interpolation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BrushSettings {
    pub mode: BrushMode,
    pub color: Rgba,
    /// Brush diameter in canvas pixels.
    pub size: f32,
    /// Master stroke opacity in `0.0..=1.0`.
    pub opacity: f32,
    /// Edge softness falloff (`0.0` = soft, `1.0` = hard).
    pub hardness: f32,
}

impl Default for BrushSettings {
    fn default() -> Self {
        Self {
            mode: BrushMode::Brush,
            color: Rgba::BLACK,
            size: 6.0,
            opacity: 1.0,
            hardness: 0.85,
        }
    }
}

/// Tightly packed RGBA8 raster pixel buffer (`width * height * 4` bytes).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CanvasBuffer {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
}

impl CanvasBuffer {
    /// Creates a new raster buffer filled with [`Rgba::TRANSPARENT`].
    #[must_use]
    pub fn new(width: u32, height: u32) -> Self {
        let len = (width as usize) * (height as usize) * 4;
        Self {
            width,
            height,
            pixels: vec![0; len],
        }
    }

    /// Creates a new raster buffer filled with `color`.
    #[must_use]
    pub fn filled(width: u32, height: u32, color: Rgba) -> Self {
        let mut buf = Self::new(width, height);
        buf.fill(color);
        buf
    }

    #[must_use]
    pub const fn width(&self) -> u32 {
        self.width
    }

    #[must_use]
    pub const fn height(&self) -> u32 {
        self.height
    }

    #[must_use]
    pub const fn full_rect(&self) -> DirtyRect {
        DirtyRect {
            x: 0,
            y: 0,
            width: self.width,
            height: self.height,
        }
    }

    /// Raw straight-alpha RGBA8 bytes in row-major order.
    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        &self.pixels
    }

    /// Fills every pixel with `color`.
    pub fn fill(&mut self, color: Rgba) {
        let (chunks, _) = self.pixels.as_chunks_mut::<4>();
        for chunk in chunks {
            chunk[0] = color.r;
            chunk[1] = color.g;
            chunk[2] = color.b;
            chunk[3] = color.a;
        }
    }

    /// Clears the buffer to transparent black.
    pub fn clear(&mut self) {
        self.pixels.fill(0);
    }

    /// Reads the pixel at `(x, y)`, returning `None` if out of bounds.
    #[must_use]
    pub fn pixel(&self, x: u32, y: u32) -> Option<Rgba> {
        let idx = self.pixel_index(x, y)?;
        Some(Rgba::new(
            self.pixels[idx],
            self.pixels[idx + 1],
            self.pixels[idx + 2],
            self.pixels[idx + 3],
        ))
    }

    fn set_pixel_raw(&mut self, x: u32, y: u32, color: Rgba) {
        if let Some(idx) = self.pixel_index(x, y) {
            self.pixels[idx] = color.r;
            self.pixels[idx + 1] = color.g;
            self.pixels[idx + 2] = color.b;
            self.pixels[idx + 3] = color.a;
        }
    }

    /// Flood-fills contiguous matching pixels starting at `(start_x, start_y)`.
    pub fn flood_fill(
        &mut self,
        start_x: u32,
        start_y: u32,
        fill_color: Rgba,
        tolerance: u8,
    ) -> Option<DirtyRect> {
        let target = self.pixel(start_x, start_y)?;
        if target == fill_color {
            return None;
        }

        let w = self.width as usize;
        let h = self.height as usize;
        let mut visited = vec![false; w * h];
        let mut queue = VecDeque::new();
        queue.push_back((start_x, start_y));
        visited[start_y as usize * w + start_x as usize] = true;

        let mut min_x = start_x;
        let mut max_x = start_x;
        let mut min_y = start_y;
        let mut max_y = start_y;

        while let Some((x, y)) = queue.pop_front() {
            self.set_pixel_raw(x, y, fill_color);
            min_x = min_x.min(x);
            max_x = max_x.max(x);
            min_y = min_y.min(y);
            max_y = max_y.max(y);

            let neighbors = [
                x.checked_sub(1).map(|nx| (nx, y)),
                (x + 1 < self.width).then_some((x + 1, y)),
                y.checked_sub(1).map(|ny| (x, ny)),
                (y + 1 < self.height).then_some((x, y + 1)),
            ];
            for (nx, ny) in neighbors.into_iter().flatten() {
                let v_idx = ny as usize * w + nx as usize;
                if visited[v_idx] {
                    continue;
                }
                if let Some(px) = self.pixel(nx, ny)
                    && px.within_tolerance(target, tolerance)
                {
                    visited[v_idx] = true;
                    queue.push_back((nx, ny));
                }
            }
        }

        Some(DirtyRect {
            x: min_x,
            y: min_y,
            width: max_x - min_x + 1,
            height: max_y - min_y + 1,
        })
    }

    /// Stamps a single circular dab centered at `(cx, cy)` and returns the modified [`DirtyRect`].
    pub fn draw_dab(&mut self, cx: f32, cy: f32, brush: &BrushSettings) -> Option<DirtyRect> {
        let radius = (brush.size * 0.5).max(0.5);
        let radius_sq = radius * radius;
        let max_x = (self.width as i32) - 1;
        let max_y = (self.height as i32) - 1;
        if max_x < 0 || max_y < 0 {
            return None;
        }

        let x0 = ((cx - radius - 1.0).floor() as i32).clamp(0, max_x);
        let x1 = ((cx + radius + 1.0).ceil() as i32).clamp(0, max_x);
        let y0 = ((cy - radius - 1.0).floor() as i32).clamp(0, max_y);
        let y1 = ((cy + radius + 1.0).ceil() as i32).clamp(0, max_y);
        if x1 < x0 || y1 < y0 {
            return None;
        }

        let opacity = brush.opacity.clamp(0.0, 1.0);
        let hardness = brush.hardness.clamp(0.0, 0.99);
        let inv_radius = 1.0 / radius;
        let inv_soft_span = 1.0 / (1.0 - hardness);
        let hard_radius_sq = (radius * hardness) * (radius * hardness);
        let src_alpha_base = (f32::from(brush.color.a) / 255.0) * opacity;

        for py in y0..=y1 {
            let dy = (py as f32 + 0.5) - cy;
            let dy_sq = dy * dy;
            let row_offset = (py as u32 * self.width) as usize;

            for px in x0..=x1 {
                let dx = (px as f32 + 0.5) - cx;
                let dist_sq = dx * dx + dy_sq;
                if dist_sq > radius_sq {
                    continue;
                }

                let falloff = if dist_sq <= hard_radius_sq {
                    1.0
                } else {
                    let norm = dist_sq.sqrt() * inv_radius;
                    (1.0 - (norm - hardness) * inv_soft_span).clamp(0.0, 1.0)
                };
                let strength = falloff * opacity;
                if strength <= 0.0 {
                    continue;
                }

                let idx = (row_offset + px as usize) * 4;
                match brush.mode {
                    BrushMode::Brush => {
                        let src_a = src_alpha_base * falloff;
                        blend_pixel_over(
                            &mut self.pixels[idx..idx + 4],
                            brush.color.r,
                            brush.color.g,
                            brush.color.b,
                            src_a,
                        );
                    }
                    BrushMode::Eraser => {
                        let remaining = 1.0 - strength;
                        let new_a = (f32::from(self.pixels[idx + 3]) * remaining).round();
                        self.pixels[idx + 3] = new_a.clamp(0.0, 255.0) as u8;
                        if self.pixels[idx + 3] == 0 {
                            self.pixels[idx] = 0;
                            self.pixels[idx + 1] = 0;
                            self.pixels[idx + 2] = 0;
                        }
                    }
                }
            }
        }

        DirtyRect::from_inclusive_bounds(x0, y0, x1, y1, self.width, self.height)
    }

    /// Draws an interpolated stroke segment from `(x0, y0)` to `(x1, y1)` and returns its combined [`DirtyRect`].
    pub fn draw_stroke_segment(
        &mut self,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        brush: &BrushSettings,
    ) -> Option<DirtyRect> {
        let dx = x1 - x0;
        let dy = y1 - y0;
        let dist = (dx * dx + dy * dy).sqrt();
        let step = (brush.size * 0.20).clamp(0.75, 4.0);
        let steps = (dist / step).ceil().max(1.0) as u32;

        let mut dirty: Option<DirtyRect> = None;
        for i in 0..=steps {
            let t = (i as f32) / (steps as f32);
            if let Some(dab_rect) = self.draw_dab(x0 + dx * t, y0 + dy * t, brush) {
                dirty = Some(match dirty {
                    Some(prev) => prev.union(dab_rect),
                    None => dab_rect,
                });
            }
        }
        dirty
    }

    /// Alpha-composites `src` over `self`, optionally multiplied by `opacity` and `tint`.
    pub fn composite_over(&mut self, src: &Self, opacity: f32, tint: Option<[u8; 3]>) {
        if self.width != src.width || self.height != src.height {
            return;
        }
        let opacity = opacity.clamp(0.0, 1.0);
        if opacity <= 0.0 {
            return;
        }

        let (dst_chunks, _) = self.pixels.as_chunks_mut::<4>();
        let (src_chunks, _) = src.pixels.as_chunks::<4>();
        for (dst_px, src_px) in dst_chunks.iter_mut().zip(src_chunks.iter()) {
            if src_px[3] == 0 {
                continue;
            }
            let src_a = (f32::from(src_px[3]) / 255.0) * opacity;
            let (r, g, b) = match tint {
                Some([tr, tg, tb]) => (tr, tg, tb),
                None => (src_px[0], src_px[1], src_px[2]),
            };
            blend_pixel_over(dst_px, r, g, b, src_a);
        }
    }

    /// Copies only the pixels within `rect` from `src` into `self`.
    pub fn copy_region_from(&mut self, src: &Self, rect: DirtyRect) {
        if self.width != src.width || self.height != src.height {
            return;
        }
        let row_bytes = (rect.width as usize) * 4;
        for row in 0..rect.height {
            let y = (rect.y + row) as usize;
            let start = (y * self.width as usize + rect.x as usize) * 4;
            let end = start + row_bytes;
            self.pixels[start..end].copy_from_slice(&src.pixels[start..end]);
        }
    }

    /// Alpha-composites only the pixels within `rect` from `src` over `self`.
    pub fn composite_region_over(
        &mut self,
        src: &Self,
        rect: DirtyRect,
        opacity: f32,
        tint: Option<[u8; 3]>,
    ) {
        if self.width != src.width || self.height != src.height {
            return;
        }
        let opacity = opacity.clamp(0.0, 1.0);
        if opacity <= 0.0 {
            return;
        }

        let row_bytes = (rect.width as usize) * 4;
        for row in 0..rect.height {
            let y = (rect.y + row) as usize;
            let start = (y * self.width as usize + rect.x as usize) * 4;
            let end = start + row_bytes;

            let (dst_chunks, _) = self.pixels[start..end].as_chunks_mut::<4>();
            let (src_chunks, _) = src.pixels[start..end].as_chunks::<4>();
            for (dst_px, src_px) in dst_chunks.iter_mut().zip(src_chunks.iter()) {
                if src_px[3] == 0 {
                    continue;
                }
                let src_a = (f32::from(src_px[3]) / 255.0) * opacity;
                let (r, g, b) = match tint {
                    Some([tr, tg, tb]) => (tr, tg, tb),
                    None => (src_px[0], src_px[1], src_px[2]),
                };
                blend_pixel_over(dst_px, r, g, b, src_a);
            }
        }
    }

    /// Writes the tightly packed RGBA8 bytes of `rect` into `out` (resizing `out` cleanly).
    pub fn write_region_rgba(&self, rect: DirtyRect, out: &mut Vec<u8>) {
        let row_bytes = (rect.width as usize) * 4;
        out.resize(row_bytes * rect.height as usize, 0);
        for row in 0..rect.height {
            let src_y = (rect.y + row) as usize;
            let src_start = (src_y * self.width as usize + rect.x as usize) * 4;
            let dst_start = (row as usize) * row_bytes;
            out[dst_start..dst_start + row_bytes]
                .copy_from_slice(&self.pixels[src_start..src_start + row_bytes]);
        }
    }

    /// Overwrites the pixels inside `rect` with tightly packed RGBA8 bytes from `rgba`.
    pub fn apply_region_rgba(&mut self, rect: DirtyRect, rgba: &[u8]) {
        let row_bytes = (rect.width as usize) * 4;
        if rgba.len() != row_bytes * rect.height as usize {
            return;
        }
        for row in 0..rect.height {
            let dst_y = (rect.y + row) as usize;
            let dst_start = (dst_y * self.width as usize + rect.x as usize) * 4;
            let src_start = (row as usize) * row_bytes;
            self.pixels[dst_start..dst_start + row_bytes]
                .copy_from_slice(&rgba[src_start..src_start + row_bytes]);
        }
    }

    fn pixel_index(&self, x: u32, y: u32) -> Option<usize> {
        if x >= self.width || y >= self.height {
            return None;
        }
        Some(((y * self.width + x) as usize) * 4)
    }
}

fn blend_pixel_over(dst: &mut [u8], src_r: u8, src_g: u8, src_b: u8, src_a: f32) {
    if src_a <= 0.0 {
        return;
    }
    let dst_a = f32::from(dst[3]) / 255.0;
    let out_a = src_a + dst_a * (1.0 - src_a);
    if out_a <= 0.0 {
        dst.fill(0);
        return;
    }

    let inv_out_a = 1.0 / out_a;
    let blend_channel = |s: u8, d: u8| -> u8 {
        let val = (f32::from(s) * src_a + f32::from(d) * dst_a * (1.0 - src_a)) * inv_out_a;
        val.round().clamp(0.0, 255.0) as u8
    };

    dst[0] = blend_channel(src_r, dst[0]);
    dst[1] = blend_channel(src_g, dst[1]);
    dst[2] = blend_channel(src_b, dst[2]);
    dst[3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brush_stroke_paints_and_eraser_clears() {
        let mut buf = CanvasBuffer::new(32, 32);
        let brush = BrushSettings {
            mode: BrushMode::Brush,
            color: Rgba::new(200, 50, 80, 255),
            size: 6.0,
            opacity: 1.0,
            hardness: 1.0,
        };
        let dirty = buf
            .draw_stroke_segment(8.0, 16.0, 24.0, 16.0, &brush)
            .expect("stroke produces dirty rect");
        assert!(dirty.width >= 16);

        let mid = buf.pixel(16, 16).expect("pixel inside canvas");
        assert!(mid.a > 200);
        assert_eq!(mid.r, 200);

        let eraser = BrushSettings {
            mode: BrushMode::Eraser,
            size: 8.0,
            opacity: 1.0,
            hardness: 1.0,
            ..brush
        };
        buf.draw_dab(16.0, 16.0, &eraser);
        let erased = buf.pixel(16, 16).expect("pixel inside canvas");
        assert_eq!(erased.a, 0);
    }

    #[test]
    fn flood_fill_stops_at_enclosed_border() {
        let mut buf = CanvasBuffer::new(10, 10);
        let border = BrushSettings {
            mode: BrushMode::Brush,
            color: Rgba::BLACK,
            size: 1.0,
            opacity: 1.0,
            hardness: 1.0,
        };
        // Draw closed box around (3..=6, 3..=6)
        buf.draw_stroke_segment(2.5, 2.5, 7.5, 2.5, &border);
        buf.draw_stroke_segment(7.5, 2.5, 7.5, 7.5, &border);
        buf.draw_stroke_segment(7.5, 7.5, 2.5, 7.5, &border);
        buf.draw_stroke_segment(2.5, 7.5, 2.5, 2.5, &border);

        let fill = Rgba::new(40, 180, 240, 255);
        buf.flood_fill(5, 5, fill, 12).expect("flood fill rect");
        assert_eq!(buf.pixel(5, 5), Some(fill));
        assert_eq!(buf.pixel(0, 0), Some(Rgba::TRANSPARENT));
    }

    #[test]
    fn region_composite_and_extract_matches_full() {
        let mut full = CanvasBuffer::filled(16, 16, Rgba::WHITE);
        let mut layer = CanvasBuffer::new(16, 16);
        let brush = BrushSettings::default();
        let rect = layer
            .draw_stroke_segment(4.0, 4.0, 10.0, 10.0, &brush)
            .expect("dirty rect");

        full.composite_over(&layer, 1.0, None);

        let mut region_dst = CanvasBuffer::filled(16, 16, Rgba::WHITE);
        region_dst.composite_region_over(&layer, rect, 1.0, None);

        let mut full_bytes = Vec::new();
        let mut region_bytes = Vec::new();
        full.write_region_rgba(rect, &mut full_bytes);
        region_dst.write_region_rgba(rect, &mut region_bytes);
        assert_eq!(full_bytes, region_bytes);
    }
}
