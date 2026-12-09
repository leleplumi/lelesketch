//! Raster RGBA pixel buffer, blend modes, dirty-region tracking, flood fill, and brush primitives.

use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

use crate::selection::SelectionMask;

/// Straight-alpha RGBA8 color.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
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

/// Layer compositing blend modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum BlendMode {
    #[default]
    Normal,
    Multiply,
    Screen,
    Overlay,
    Add,
}

impl BlendMode {
    pub const ALL: [Self; 5] = [
        Self::Normal,
        Self::Multiply,
        Self::Screen,
        Self::Overlay,
        Self::Add,
    ];

    #[inline]
    fn blend_channel(self, s: f32, d: f32) -> f32 {
        match self {
            Self::Normal => s,
            Self::Multiply => s * d,
            Self::Screen => 1.0 - (1.0 - s) * (1.0 - d),
            Self::Overlay => {
                if d < 0.5 {
                    2.0 * s * d
                } else {
                    1.0 - 2.0 * (1.0 - s) * (1.0 - d)
                }
            }
            Self::Add => (s + d).min(1.0),
        }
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

/// Source of brush pressure modulation (Windows Ink stylus, mouse velocity, or both).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum PressureMode {
    Off,
    Pen,
    Velocity,
    #[default]
    Auto,
}

impl PressureMode {
    pub const ALL: [Self; 4] = [Self::Auto, Self::Pen, Self::Velocity, Self::Off];
}

/// Live canvas mirror/symmetry axes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct SymmetrySettings {
    pub mirror_x: bool,
    pub mirror_y: bool,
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
    /// Disables anti-aliased edge smoothing/halftones for crisp pixelated strokes.
    pub pixelated: bool,
    /// Stabilizer smoothing factor (`0.0` = raw, `0.9` = strong).
    pub smoothing: f32,
    pub pressure_mode: PressureMode,
    pub pressure_size: bool,
    pub pressure_opacity: bool,
    pub pressure_hardness: bool,
    /// Minimum size multiplier at lightest touch (`0.02..=1.0`).
    pub pressure_min_size: f32,
    /// Minimum opacity multiplier at lightest touch (`0.02..=1.0`).
    pub pressure_min_opacity: f32,
    /// Sensitivity gamma curve (`< 1.0` softer/easier, `> 1.0` firmer).
    pub pressure_gamma: f32,
    /// Temporal pressure smoothing factor (`0.0..=0.85`).
    pub pressure_smoothing: f32,
}

impl Default for BrushSettings {
    fn default() -> Self {
        Self {
            mode: BrushMode::Brush,
            color: Rgba::BLACK,
            size: 6.0,
            opacity: 1.0,
            hardness: 0.85,
            pixelated: false,
            smoothing: 0.25,
            pressure_mode: PressureMode::Auto,
            pressure_size: true,
            pressure_opacity: false,
            pressure_hardness: false,
            pressure_min_size: 0.15,
            pressure_min_opacity: 0.20,
            pressure_gamma: 1.0,
            pressure_smoothing: 0.50,
        }
    }
}

impl BrushSettings {
    /// Applies the configured sensitivity gamma curve to normalized pressure `0.0..=1.0`.
    #[must_use]
    pub fn curved_pressure(&self, raw_pressure: f32) -> f32 {
        let gamma = self.pressure_gamma.clamp(0.3, 2.5);
        raw_pressure.clamp(0.02, 1.0).powf(gamma).clamp(0.0, 1.0)
    }

    /// Returns a dab-adjusted copy scaled by normalized pressure `0.0..=1.0`.
    #[must_use]
    pub fn with_pressure(mut self, pressure: f32) -> Self {
        if self.pressure_mode != PressureMode::Off {
            let p = self.curved_pressure(pressure);
            if self.pressure_size {
                let min_s = self.pressure_min_size.clamp(0.02, 1.0);
                self.size = (self.size * (min_s + (1.0 - min_s) * p)).max(1.0);
            }
            if self.pressure_opacity {
                let min_o = self.pressure_min_opacity.clamp(0.02, 1.0);
                self.opacity = (self.opacity * (min_o + (1.0 - min_o) * p)).clamp(0.02, 1.0);
            }
            if self.pressure_hardness {
                let min_h = 0.25 * self.hardness;
                self.hardness = (min_h + (self.hardness - min_h) * p).clamp(0.0, 1.0);
            }
        }
        self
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

    /// Wraps an existing tightly packed RGBA8 byte vector into a [`CanvasBuffer`].
    #[must_use]
    pub fn from_rgba_vec(width: u32, height: u32, pixels: Vec<u8>) -> Option<Self> {
        let expected = (width as usize)
            .checked_mul(height as usize)?
            .checked_mul(4)?;
        if pixels.len() != expected {
            return None;
        }
        Some(Self {
            width,
            height,
            pixels,
        })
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
    pub fn as_bytes_mut(&mut self) -> &mut [u8] {
        &mut self.pixels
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

    /// Returns `true` if any pixel has non-zero alpha.
    #[must_use]
    pub fn has_ink(&self) -> bool {
        self.pixels.iter().skip(3).step_by(4).any(|&a| a > 0)
    }

    /// Tight bounding box of all non-transparent pixels, or `None` if empty.
    #[must_use]
    pub fn content_bounds(&self) -> Option<DirtyRect> {
        let mut min_x = u32::MAX;
        let mut max_x = 0u32;
        let mut min_y = u32::MAX;
        let mut max_y = 0u32;
        for y in 0..self.height {
            let row = (y as usize) * (self.width as usize);
            for x in 0..self.width {
                if self.pixels[(row + x as usize) * 4 + 3] > 0 {
                    min_x = min_x.min(x);
                    max_x = max_x.max(x);
                    min_y = min_y.min(y);
                    max_y = max_y.max(y);
                }
            }
        }
        if min_x > max_x || min_y > max_y {
            return None;
        }
        Some(DirtyRect {
            x: min_x,
            y: min_y,
            width: max_x - min_x + 1,
            height: max_y - min_y + 1,
        })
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

    pub(crate) fn set_pixel_unchecked(&mut self, x: u32, y: u32, color: Rgba) {
        if let Some(idx) = self.pixel_index(x, y) {
            self.pixels[idx] = color.r;
            self.pixels[idx + 1] = color.g;
            self.pixels[idx + 2] = color.b;
            self.pixels[idx + 3] = color.a;
        }
    }

    /// Bilinearly samples the buffer at floating-point pixel coordinates `(u, v)`.
    #[must_use]
    pub fn sample_bilinear(&self, u: f32, v: f32) -> Rgba {
        let fx = (u - 0.5).clamp(0.0, (self.width.saturating_sub(1)) as f32);
        let fy = (v - 0.5).clamp(0.0, (self.height.saturating_sub(1)) as f32);
        let x0 = fx.floor() as u32;
        let y0 = fy.floor() as u32;
        let x1 = (x0 + 1).min(self.width.saturating_sub(1));
        let y1 = (y0 + 1).min(self.height.saturating_sub(1));
        let tx = fx - x0 as f32;
        let ty = fy - y0 as f32;

        let p00 = self.pixel(x0, y0).unwrap_or(Rgba::TRANSPARENT);
        let p10 = self.pixel(x1, y0).unwrap_or(Rgba::TRANSPARENT);
        let p01 = self.pixel(x0, y1).unwrap_or(Rgba::TRANSPARENT);
        let p11 = self.pixel(x1, y1).unwrap_or(Rgba::TRANSPARENT);

        let bilerp_premul =
            |c00: u8, a00: u8, c10: u8, a10: u8, c01: u8, a01: u8, c11: u8, a11: u8| -> f32 {
                let v00 = f32::from(c00) * (f32::from(a00) / 255.0);
                let v10 = f32::from(c10) * (f32::from(a10) / 255.0);
                let v01 = f32::from(c01) * (f32::from(a01) / 255.0);
                let v11 = f32::from(c11) * (f32::from(a11) / 255.0);
                let top = v00 + (v10 - v00) * tx;
                let bot = v01 + (v11 - v01) * tx;
                top + (bot - top) * ty
            };

        let a0 = f32::from(p00.a) + (f32::from(p10.a) - f32::from(p00.a)) * tx;
        let a1 = f32::from(p01.a) + (f32::from(p11.a) - f32::from(p01.a)) * tx;
        let a = a0 + (a1 - a0) * ty;
        if a <= 0.5 {
            return Rgba::TRANSPARENT;
        }
        let inv_a = 255.0 / a;
        let r = (bilerp_premul(p00.r, p00.a, p10.r, p10.a, p01.r, p01.a, p11.r, p11.a) * inv_a)
            .round()
            .clamp(0.0, 255.0) as u8;
        let g = (bilerp_premul(p00.g, p00.a, p10.g, p10.a, p01.g, p01.a, p11.g, p11.a) * inv_a)
            .round()
            .clamp(0.0, 255.0) as u8;
        let b = (bilerp_premul(p00.b, p00.a, p10.b, p10.a, p01.b, p01.a, p11.b, p11.a) * inv_a)
            .round()
            .clamp(0.0, 255.0) as u8;
        Rgba::new(r, g, b, a.round().clamp(0.0, 255.0) as u8)
    }

    pub(crate) fn blend_pixel_at(&mut self, x: u32, y: u32, color: Rgba, opacity: f32) {
        if let Some(idx) = self.pixel_index(x, y) {
            let src_a = (f32::from(color.a) / 255.0) * opacity.clamp(0.0, 1.0);
            blend_pixel_with_mode(
                &mut self.pixels[idx..idx + 4],
                color.r,
                color.g,
                color.b,
                src_a,
                BlendMode::Normal,
            );
        }
    }

    /// Mirrors all pixels horizontally in place.
    pub fn flip_horizontal(&mut self) {
        let w = self.width as usize;
        for y in 0..self.height as usize {
            let row = y * w * 4;
            for x in 0..(w / 2) {
                let a = row + x * 4;
                let b = row + (w - 1 - x) * 4;
                for c in 0..4 {
                    self.pixels.swap(a + c, b + c);
                }
            }
        }
    }

    /// Mirrors all pixels vertically in place.
    pub fn flip_vertical(&mut self) {
        let w = self.width as usize;
        let row_bytes = w * 4;
        for y in 0..(self.height as usize / 2) {
            let top = y * row_bytes;
            let bot = (self.height as usize - 1 - y) * row_bytes;
            for i in 0..row_bytes {
                self.pixels.swap(top + i, bot + i);
            }
        }
    }

    /// Flood-fills contiguous matching pixels starting at `(start_x, start_y)`,
    /// optionally constrained to `selection` and `alpha_lock`.
    pub fn flood_fill(
        &mut self,
        start_x: u32,
        start_y: u32,
        fill_color: Rgba,
        tolerance: u8,
        alpha_lock: bool,
        selection: Option<&SelectionMask>,
    ) -> Option<DirtyRect> {
        if let Some(sel) = selection
            && !sel.contains(start_x, start_y)
        {
            return None;
        }
        let target = self.pixel(start_x, start_y)?;
        if alpha_lock && target.a == 0 {
            return None;
        }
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
            let cur = self.pixel(x, y).unwrap_or(Rgba::TRANSPARENT);
            let applied = if alpha_lock {
                Rgba::new(fill_color.r, fill_color.g, fill_color.b, cur.a)
            } else {
                fill_color
            };
            self.set_pixel_unchecked(x, y, applied);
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
                if let Some(sel) = selection
                    && !sel.contains(nx, ny)
                {
                    continue;
                }
                let v_idx = ny as usize * w + nx as usize;
                if visited[v_idx] {
                    continue;
                }
                if let Some(px) = self.pixel(nx, ny)
                    && (!alpha_lock || px.a > 0)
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

    /// Snaps a coordinate to the pixel grid for crisp pixelated brush dabs.
    fn snap_pixel_center(v: f32, size_px: i32) -> f32 {
        if size_px <= 1 || size_px % 2 == 1 {
            v.floor() + 0.5
        } else {
            v.round()
        }
    }

    /// Stamps a single circular dab centered at `(cx, cy)` respecting `alpha_lock` and `selection`.
    pub fn draw_dab(
        &mut self,
        cx: f32,
        cy: f32,
        brush: &BrushSettings,
        alpha_lock: bool,
        selection: Option<&SelectionMask>,
    ) -> Option<DirtyRect> {
        let max_x = (self.width as i32) - 1;
        let max_y = (self.height as i32) - 1;
        if max_x < 0 || max_y < 0 {
            return None;
        }

        let opacity = brush.opacity.clamp(0.0, 1.0);
        if opacity <= 0.0 {
            return None;
        }

        let (cx, cy, radius, radius_sq, single_pixel) = if brush.pixelated {
            let size_px = brush.size.round().max(1.0) as i32;
            let sx = Self::snap_pixel_center(cx, size_px);
            let sy = Self::snap_pixel_center(cy, size_px);
            let r = (size_px as f32) * 0.5;
            (sx, sy, r, r * r, size_px == 1)
        } else {
            let r = (brush.size * 0.5).max(0.5);
            (cx, cy, r, r * r, false)
        };

        let (x0, x1, y0, y1) = if single_pixel {
            let px = cx.floor() as i32;
            let py = cy.floor() as i32;
            if px < 0 || px > max_x || py < 0 || py > max_y {
                return None;
            }
            (px, px, py, py)
        } else {
            let pad = if brush.pixelated { 0.0 } else { 1.0 };
            let x0 = ((cx - radius - pad).floor() as i32).clamp(0, max_x);
            let x1 = ((cx + radius + pad).ceil() as i32).clamp(0, max_x);
            let y0 = ((cy - radius - pad).floor() as i32).clamp(0, max_y);
            let y1 = ((cy + radius + pad).ceil() as i32).clamp(0, max_y);
            if x1 < x0 || y1 < y0 {
                return None;
            }
            (x0, x1, y0, y1)
        };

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
                if let Some(sel) = selection
                    && !sel.contains(px as u32, py as u32)
                {
                    continue;
                }
                if !single_pixel {
                    let dx = (px as f32 + 0.5) - cx;
                    let dist_sq = dx * dx + dy_sq;
                    if dist_sq > radius_sq {
                        continue;
                    }
                    let falloff = if brush.pixelated || dist_sq <= hard_radius_sq {
                        1.0
                    } else {
                        let norm = dist_sq.sqrt() * inv_radius;
                        (1.0 - (norm - hardness) * inv_soft_span).clamp(0.0, 1.0)
                    };
                    let strength = falloff * opacity;
                    if strength <= 0.0 {
                        continue;
                    }
                    self.apply_dab_pixel(
                        row_offset + px as usize,
                        brush,
                        src_alpha_base,
                        falloff,
                        strength,
                        alpha_lock,
                    );
                } else {
                    self.apply_dab_pixel(
                        row_offset + px as usize,
                        brush,
                        src_alpha_base,
                        1.0,
                        opacity,
                        alpha_lock,
                    );
                }
            }
        }

        DirtyRect::from_inclusive_bounds(x0, y0, x1, y1, self.width, self.height)
    }

    fn apply_dab_pixel(
        &mut self,
        pixel_index: usize,
        brush: &BrushSettings,
        src_alpha_base: f32,
        falloff: f32,
        strength: f32,
        alpha_lock: bool,
    ) {
        let idx = pixel_index * 4;
        match brush.mode {
            BrushMode::Brush => {
                let dst_alpha = self.pixels[idx + 3];
                if alpha_lock && dst_alpha == 0 {
                    return;
                }
                let src_a = src_alpha_base * falloff;
                blend_pixel_with_mode(
                    &mut self.pixels[idx..idx + 4],
                    brush.color.r,
                    brush.color.g,
                    brush.color.b,
                    src_a,
                    BlendMode::Normal,
                );
                if alpha_lock {
                    self.pixels[idx + 3] = dst_alpha;
                }
            }
            BrushMode::Eraser => {
                if alpha_lock {
                    return;
                }
                let remaining = (1.0 - strength).max(0.0);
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

    /// Draws an interpolated stroke segment from `from` to `to` and returns its combined [`DirtyRect`].
    pub fn draw_stroke_segment(
        &mut self,
        from: (f32, f32),
        to: (f32, f32),
        brush: &BrushSettings,
        alpha_lock: bool,
        selection: Option<&SelectionMask>,
    ) -> Option<DirtyRect> {
        let (x0, y0) = from;
        let (x1, y1) = to;
        let dx = x1 - x0;
        let dy = y1 - y0;
        let dist = (dx * dx + dy * dy).sqrt();
        let size_px = brush.size.round().max(1.0) as i32;
        let step = if brush.pixelated {
            if size_px <= 2 {
                0.5
            } else {
                (brush.size * 0.20).clamp(0.5, 2.5)
            }
        } else {
            (brush.size * 0.20).clamp(0.75, 4.0)
        };
        let steps = (dist / step).ceil().max(1.0) as u32;

        let mut dirty: Option<DirtyRect> = None;
        let mut prev_snapped: Option<(i32, i32)> = None;
        for i in 0..=steps {
            let t = (i as f32) / (steps as f32);
            let px = x0 + dx * t;
            let py = y0 + dy * t;
            if brush.pixelated {
                let key = (
                    (Self::snap_pixel_center(px, size_px) * 2.0).round() as i32,
                    (Self::snap_pixel_center(py, size_px) * 2.0).round() as i32,
                );
                if prev_snapped == Some(key) {
                    continue;
                }
                prev_snapped = Some(key);
            }
            if let Some(dab_rect) = self.draw_dab(px, py, brush, alpha_lock, selection) {
                dirty = Some(match dirty {
                    Some(prev) => prev.union(dab_rect),
                    None => dab_rect,
                });
            }
        }
        dirty
    }

    /// Alpha-composites `src` over `self` using `blend_mode`, `opacity`, and optional `tint`.
    pub fn composite_over_with_mode(
        &mut self,
        src: &Self,
        opacity: f32,
        tint: Option<[u8; 3]>,
        blend_mode: BlendMode,
    ) {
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
            blend_pixel_with_mode(dst_px, r, g, b, src_a, blend_mode);
        }
    }

    /// Alpha-composites `src` over `self` in [`BlendMode::Normal`].
    pub fn composite_over(&mut self, src: &Self, opacity: f32, tint: Option<[u8; 3]>) {
        self.composite_over_with_mode(src, opacity, tint, BlendMode::Normal);
    }

    /// Clears only the pixels within `rect` to transparent zero.
    pub fn clear_region(&mut self, rect: DirtyRect) {
        let row_bytes = (rect.width as usize) * 4;
        for row in 0..rect.height {
            let y = (rect.y + row) as usize;
            let start = (y * self.width as usize + rect.x as usize) * 4;
            let end = start + row_bytes;
            self.pixels[start..end].fill(0);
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
        blend_mode: BlendMode,
    ) {
        if self.width != src.width || self.height != src.height {
            return;
        }
        let opacity = opacity.clamp(0.0, 1.0);
        if opacity <= 0.0 {
            return;
        }

        let fast_opaque_copy =
            tint.is_none() && blend_mode == BlendMode::Normal && opacity >= 0.999;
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
                if fast_opaque_copy && src_px[3] == 255 {
                    *dst_px = *src_px;
                    continue;
                }
                let src_a = (f32::from(src_px[3]) / 255.0) * opacity;
                let (r, g, b) = match tint {
                    Some([tr, tg, tb]) => (tr, tg, tb),
                    None => (src_px[0], src_px[1], src_px[2]),
                };
                blend_pixel_with_mode(dst_px, r, g, b, src_a, blend_mode);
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

fn blend_pixel_with_mode(
    dst: &mut [u8],
    src_r: u8,
    src_g: u8,
    src_b: u8,
    src_a: f32,
    mode: BlendMode,
) {
    if src_a <= 0.0 {
        return;
    }
    let dst_a = f32::from(dst[3]) / 255.0;
    let out_a = src_a + dst_a * (1.0 - src_a);
    if out_a <= 0.0 {
        dst.fill(0);
        return;
    }

    let sr = f32::from(src_r) / 255.0;
    let sg = f32::from(src_g) / 255.0;
    let sb = f32::from(src_b) / 255.0;
    let dr = f32::from(dst[0]) / 255.0;
    let dg = f32::from(dst[1]) / 255.0;
    let db = f32::from(dst[2]) / 255.0;

    let inv_out_a = 1.0 / out_a;
    let mix_channel = |s: f32, d: f32| -> u8 {
        let blended = if dst_a > 0.0 {
            mode.blend_channel(s, d)
        } else {
            s
        };
        let premul = src_a * ((1.0 - dst_a) * s + dst_a * blended) + (1.0 - src_a) * dst_a * d;
        (premul * inv_out_a * 255.0).round().clamp(0.0, 255.0) as u8
    };

    dst[0] = mix_channel(sr, dr);
    dst[1] = mix_channel(sg, dg);
    dst[2] = mix_channel(sb, db);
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
            ..BrushSettings::default()
        };
        let dirty = buf
            .draw_stroke_segment((8.0, 16.0), (24.0, 16.0), &brush, false, None)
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
        buf.draw_dab(16.0, 16.0, &eraser, false, None);
        let erased = buf.pixel(16, 16).expect("pixel inside canvas");
        assert_eq!(erased.a, 0);
    }

    #[test]
    fn alpha_lock_protects_transparent_pixels() {
        let mut buf = CanvasBuffer::new(16, 16);
        let initial = BrushSettings {
            color: Rgba::new(20, 20, 20, 255),
            size: 4.0,
            hardness: 1.0,
            ..BrushSettings::default()
        };
        buf.draw_dab(8.0, 8.0, &initial, false, None);

        let shade = BrushSettings {
            color: Rgba::new(255, 0, 0, 255),
            size: 14.0,
            hardness: 1.0,
            ..BrushSettings::default()
        };
        buf.draw_dab(8.0, 8.0, &shade, true, None);
        assert_eq!(buf.pixel(8, 8).unwrap().r, 255);
        assert_eq!(buf.pixel(1, 1).unwrap().a, 0);
    }

    #[test]
    fn multiply_blend_darkens_underlying_color() {
        let mut dst = CanvasBuffer::filled(4, 4, Rgba::new(200, 100, 50, 255));
        let src = CanvasBuffer::filled(4, 4, Rgba::new(128, 255, 255, 255));
        dst.composite_over_with_mode(&src, 1.0, None, BlendMode::Multiply);
        let px = dst.pixel(0, 0).unwrap();
        assert!(px.r < 110);
        assert_eq!(px.g, 100);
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
            ..BrushSettings::default()
        };
        buf.draw_stroke_segment((2.5, 2.5), (7.5, 2.5), &border, false, None);
        buf.draw_stroke_segment((7.5, 2.5), (7.5, 7.5), &border, false, None);
        buf.draw_stroke_segment((7.5, 7.5), (2.5, 7.5), &border, false, None);
        buf.draw_stroke_segment((2.5, 7.5), (2.5, 2.5), &border, false, None);

        let fill = Rgba::new(40, 180, 240, 255);
        buf.flood_fill(5, 5, fill, 12, false, None)
            .expect("flood fill rect");
        assert_eq!(buf.pixel(5, 5), Some(fill));
        assert_eq!(buf.pixel(0, 0), Some(Rgba::TRANSPARENT));
    }

    #[test]
    fn region_composite_and_extract_matches_full() {
        let mut full = CanvasBuffer::filled(16, 16, Rgba::WHITE);
        let mut layer = CanvasBuffer::new(16, 16);
        let brush = BrushSettings::default();
        let rect = layer
            .draw_stroke_segment((4.0, 4.0), (10.0, 10.0), &brush, false, None)
            .expect("dirty rect");

        full.composite_over(&layer, 1.0, None);

        let mut region_dst = CanvasBuffer::filled(16, 16, Rgba::WHITE);
        region_dst.composite_region_over(&layer, rect, 1.0, None, BlendMode::Normal);

        let mut full_bytes = Vec::new();
        let mut region_bytes = Vec::new();
        full.write_region_rgba(rect, &mut full_bytes);
        region_dst.write_region_rgba(rect, &mut region_bytes);
        assert_eq!(full_bytes, region_bytes);
    }

    #[test]
    fn pixelated_brush_produces_no_halftone_edge_pixels() {
        let mut buf = CanvasBuffer::new(24, 24);
        let brush = BrushSettings {
            mode: BrushMode::Brush,
            color: Rgba::BLACK,
            size: 5.0,
            opacity: 1.0,
            hardness: 0.1,
            pixelated: true,
            ..BrushSettings::default()
        };
        buf.draw_stroke_segment((3.2, 4.7), (19.8, 17.3), &brush, false, None)
            .expect("pixelated stroke dirty rect");

        let mut opaque_count = 0usize;
        let (chunks, _) = buf.as_bytes().as_chunks::<4>();
        for px in chunks {
            let a = px[3];
            assert!(
                a == 0 || a == 255,
                "expected binary alpha with pixelated=true, got {a}"
            );
            if a == 255 {
                opaque_count += 1;
            }
        }
        assert!(opaque_count > 20);

        let eraser = BrushSettings {
            mode: BrushMode::Eraser,
            size: 1.0,
            opacity: 1.0,
            pixelated: true,
            ..BrushSettings::default()
        };
        buf.draw_dab(10.3, 10.6, &eraser, false, None);
        assert_eq!(buf.pixel(10, 10).unwrap().a, 0);
    }

    #[test]
    fn pressure_curve_and_minimums_scale_brush_correctly() {
        let mut soft = BrushSettings {
            size: 20.0,
            opacity: 1.0,
            hardness: 0.8,
            pressure_mode: PressureMode::Pen,
            pressure_size: true,
            pressure_opacity: true,
            pressure_hardness: true,
            pressure_min_size: 0.10,
            pressure_min_opacity: 0.25,
            pressure_gamma: 0.5,
            ..BrushSettings::default()
        };
        assert!(soft.curved_pressure(0.25) > 0.45);
        let light = soft.with_pressure(0.0);
        // gamma=0.5 amplifies low pressure (0.02^0.5 ~= 0.1414 -> size ~= 4.54)
        assert!(light.size > 4.0 && light.size < 5.5);
        assert!(light.opacity >= 0.30 && light.opacity <= 0.45);
        assert!(light.hardness < 0.8);

        soft.pressure_gamma = 1.0;
        let linear_light = soft.with_pressure(0.0);
        assert!((linear_light.size - 2.36).abs() < 0.3);

        soft.pressure_gamma = 2.0;
        assert!(soft.curved_pressure(0.5) < 0.30);
    }
}
