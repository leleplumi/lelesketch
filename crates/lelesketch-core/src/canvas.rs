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
        if self.a == 0 && other.a == 0 {
            return true;
        }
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
    Darken,
    Lighten,
    ColorDodge,
    SoftLight,
    Difference,
}

impl BlendMode {
    pub const ALL: [Self; 10] = [
        Self::Normal,
        Self::Multiply,
        Self::Screen,
        Self::Overlay,
        Self::Add,
        Self::Darken,
        Self::Lighten,
        Self::ColorDodge,
        Self::SoftLight,
        Self::Difference,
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
            Self::Darken => s.min(d),
            Self::Lighten => s.max(d),
            Self::ColorDodge => {
                if s >= 0.9999 {
                    1.0
                } else {
                    (d / (1.0 - s)).min(1.0)
                }
            }
            Self::SoftLight => {
                if s <= 0.5 {
                    d - (1.0 - 2.0 * s) * d * (1.0 - d)
                } else {
                    let g = if d <= 0.25 {
                        ((16.0 * d - 12.0) * d + 4.0) * d
                    } else {
                        d.sqrt()
                    };
                    d + (2.0 * s - 1.0) * (g - d)
                }
            }
            Self::Difference => (d - s).abs(),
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
    Smudge,
    Blur,
}

/// Shape/texture profile of a brush dab.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum BrushTip {
    #[default]
    Round,
    Calligraphy,
    Chalk,
    Splatter,
}

impl BrushTip {
    pub const ALL: [Self; 4] = [Self::Round, Self::Calligraphy, Self::Chalk, Self::Splatter];
}

/// Anchor point with cubic Bézier tangent offsets relative to `pos`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BezierNode {
    pub pos: (f32, f32),
    /// Control handle offset entering `pos` (`(0.0, 0.0)` = sharp corner).
    pub in_offset: (f32, f32),
    /// Control handle offset leaving `pos` (`(0.0, 0.0)` = sharp corner).
    pub out_offset: (f32, f32),
    /// When `true`, `in_offset` and `out_offset` move independently (`Alt` break).
    pub broken: bool,
}

impl BezierNode {
    #[must_use]
    pub const fn corner(pos: (f32, f32)) -> Self {
        Self {
            pos,
            in_offset: (0.0, 0.0),
            out_offset: (0.0, 0.0),
            broken: false,
        }
    }

    #[must_use]
    pub fn in_handle(self) -> (f32, f32) {
        (self.pos.0 + self.in_offset.0, self.pos.1 + self.in_offset.1)
    }

    #[must_use]
    pub fn out_handle(self) -> (f32, f32) {
        (
            self.pos.0 + self.out_offset.0,
            self.pos.1 + self.out_offset.1,
        )
    }
}

/// Vector-to-raster geometric shape modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ShapeKind {
    #[default]
    Rect,
    Ellipse,
    Polygon,
    Bezier,
}

/// Fill & stroke styling options for geometric shapes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShapeOptions {
    pub fill: bool,
    pub stroke: bool,
    pub stroke_width: f32,
}

impl Default for ShapeOptions {
    fn default() -> Self {
        Self {
            fill: false,
            stroke: true,
            stroke_width: 4.0,
        }
    }
}

/// Gradient interpolation shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GradientKind {
    #[default]
    Linear,
    Radial,
}

/// Built-in brush presets inspired by sketching, inking, painting & pixel-art workflows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrushPreset {
    Pencil,
    Fineliner,
    InkPen,
    Calligraphy,
    Marker,
    SoftAirbrush,
    Charcoal,
    Pixel,
}

impl BrushPreset {
    pub const ALL: [Self; 8] = [
        Self::Pencil,
        Self::Fineliner,
        Self::InkPen,
        Self::Calligraphy,
        Self::Marker,
        Self::SoftAirbrush,
        Self::Charcoal,
        Self::Pixel,
    ];

    pub fn apply(self, brush: &mut BrushSettings) {
        brush.mode = BrushMode::Brush;
        brush.pixelated = false;
        brush.tip = BrushTip::Round;
        brush.tip_angle_deg = -38.0;
        brush.tip_roundness = 1.0;
        brush.tip_scatter = 0.0;
        match self {
            Self::Pencil => {
                brush.tip = BrushTip::Round;
                brush.size = 3.5;
                brush.opacity = 0.85;
                brush.hardness = 0.72;
                brush.smoothing = 0.14;
                brush.pressure_size = true;
                brush.pressure_opacity = true;
                brush.pressure_hardness = false;
                brush.pressure_min_size = 0.30;
                brush.pressure_min_opacity = 0.22;
                brush.pressure_gamma = 1.15;
            }
            Self::Fineliner => {
                brush.tip = BrushTip::Round;
                brush.size = 2.5;
                brush.opacity = 1.0;
                brush.hardness = 0.98;
                brush.smoothing = 0.42;
                brush.pressure_size = false;
                brush.pressure_opacity = false;
                brush.pressure_hardness = false;
                brush.pressure_min_size = 1.0;
                brush.pressure_min_opacity = 1.0;
                brush.pressure_gamma = 1.0;
            }
            Self::InkPen => {
                brush.tip = BrushTip::Round;
                brush.size = 6.0;
                brush.opacity = 1.0;
                brush.hardness = 0.96;
                brush.smoothing = 0.35;
                brush.pressure_size = true;
                brush.pressure_opacity = false;
                brush.pressure_hardness = false;
                brush.pressure_min_size = 0.08;
                brush.pressure_min_opacity = 1.0;
                brush.pressure_gamma = 0.85;
            }
            Self::Calligraphy => {
                brush.tip = BrushTip::Calligraphy;
                brush.tip_angle_deg = -38.0;
                brush.tip_roundness = 0.32;
                brush.size = 14.0;
                brush.opacity = 0.95;
                brush.hardness = 0.92;
                brush.smoothing = 0.32;
                brush.pressure_size = true;
                brush.pressure_opacity = false;
                brush.pressure_hardness = false;
                brush.pressure_min_size = 0.32;
                brush.pressure_min_opacity = 1.0;
                brush.pressure_gamma = 0.92;
            }
            Self::Marker => {
                brush.tip = BrushTip::Calligraphy;
                brush.tip_angle_deg = -20.0;
                brush.tip_roundness = 0.52;
                brush.size = 18.0;
                brush.opacity = 0.55;
                brush.hardness = 0.88;
                brush.smoothing = 0.24;
                brush.pressure_size = false;
                brush.pressure_opacity = true;
                brush.pressure_hardness = false;
                brush.pressure_min_size = 1.0;
                brush.pressure_min_opacity = 0.62;
                brush.pressure_gamma = 1.0;
            }
            Self::SoftAirbrush => {
                brush.tip = BrushTip::Round;
                brush.size = 34.0;
                brush.opacity = 0.28;
                brush.hardness = 0.05;
                brush.smoothing = 0.20;
                brush.pressure_size = false;
                brush.pressure_opacity = true;
                brush.pressure_hardness = true;
                brush.pressure_min_size = 0.70;
                brush.pressure_min_opacity = 0.08;
                brush.pressure_gamma = 1.35;
            }
            Self::Charcoal => {
                brush.tip = BrushTip::Chalk;
                brush.size = 16.0;
                brush.opacity = 0.74;
                brush.hardness = 0.45;
                brush.smoothing = 0.08;
                brush.pressure_size = true;
                brush.pressure_opacity = true;
                brush.pressure_hardness = true;
                brush.pressure_min_size = 0.35;
                brush.pressure_min_opacity = 0.16;
                brush.pressure_gamma = 1.15;
            }
            Self::Pixel => {
                brush.tip = BrushTip::Round;
                brush.pixelated = true;
                brush.size = 2.0;
                brush.opacity = 1.0;
                brush.hardness = 1.0;
                brush.smoothing = 0.0;
                brush.pressure_size = false;
                brush.pressure_opacity = false;
                brush.pressure_hardness = false;
                brush.pressure_min_size = 1.0;
                brush.pressure_min_opacity = 1.0;
                brush.pressure_gamma = 1.0;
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

const fn default_radial_1() -> u32 {
    1
}

const fn default_half() -> f32 {
    0.5
}

/// Live canvas mirror, N-axis radial, and kaleidoscope symmetry configuration.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SymmetrySettings {
    pub mirror_x: bool,
    pub mirror_y: bool,
    #[serde(default = "default_radial_1")]
    pub radial_segments: u32,
    #[serde(default)]
    pub kaleidoscope: bool,
    #[serde(default = "default_half")]
    pub center_x: f32,
    #[serde(default = "default_half")]
    pub center_y: f32,
}

impl Default for SymmetrySettings {
    fn default() -> Self {
        Self {
            mirror_x: false,
            mirror_y: false,
            radial_segments: 1,
            kaleidoscope: false,
            center_x: 0.5,
            center_y: 0.5,
        }
    }
}

/// Parameters controlling raster brush dabs and stroke interpolation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BrushSettings {
    pub mode: BrushMode,
    pub tip: BrushTip,
    pub tip_angle_deg: f32,
    pub tip_roundness: f32,
    pub tip_scatter: f32,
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
            tip: BrushTip::Round,
            tip_angle_deg: -45.0,
            tip_roundness: 0.45,
            tip_scatter: 0.0,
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
        self.flood_fill_advanced(
            start_x, start_y, fill_color, tolerance, 0, None, alpha_lock, selection,
        )
    }

    /// Flood-fills using optional `reference` composite (e.g. Sample All Layers) and
    /// `expand_px` (`0..=4`) dilation to close anti-aliased fringe gaps.
    #[allow(clippy::too_many_arguments)]
    pub fn flood_fill_advanced(
        &mut self,
        start_x: u32,
        start_y: u32,
        fill_color: Rgba,
        tolerance: u8,
        expand_px: u8,
        reference: Option<&Self>,
        alpha_lock: bool,
        selection: Option<&SelectionMask>,
    ) -> Option<DirtyRect> {
        if let Some(sel) = selection
            && !sel.contains(start_x, start_y)
        {
            return None;
        }
        let ref_buf = match reference {
            Some(r) if r.width() == self.width && r.height() == self.height => r,
            _ => self,
        };
        let target = ref_buf.pixel(start_x, start_y)?;
        let cur_start = self.pixel(start_x, start_y)?;
        if alpha_lock && cur_start.a == 0 {
            return None;
        }
        if reference.is_none() && target == fill_color && expand_px == 0 {
            return None;
        }

        let w = self.width as usize;
        let h = self.height as usize;
        let mut mask = vec![false; w * h];
        let mut queue = VecDeque::new();
        queue.push_back((start_x, start_y));
        mask[start_y as usize * w + start_x as usize] = true;

        let mut min_x = start_x;
        let mut max_x = start_x;
        let mut min_y = start_y;
        let mut max_y = start_y;

        while let Some((x, y)) = queue.pop_front() {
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
                if mask[v_idx] {
                    continue;
                }
                if let Some(px) = ref_buf.pixel(nx, ny)
                    && (!alpha_lock || self.pixel(nx, ny).is_some_and(|dst| dst.a > 0))
                    && px.within_tolerance(target, tolerance)
                {
                    mask[v_idx] = true;
                    queue.push_back((nx, ny));
                }
            }
        }

        // Optional anti-gap fringe expansion (1..=4 px)
        for _ in 0..expand_px.min(4) {
            let mut next_edge = Vec::new();
            let y0 = min_y.saturating_sub(1);
            let y1 = (max_y + 1).min(self.height - 1);
            let x0 = min_x.saturating_sub(1);
            let x1 = (max_x + 1).min(self.width - 1);
            for y in y0..=y1 {
                for x in x0..=x1 {
                    let idx = y as usize * w + x as usize;
                    if mask[idx] {
                        continue;
                    }
                    if let Some(sel) = selection
                        && !sel.contains(x, y)
                    {
                        continue;
                    }
                    if alpha_lock && self.pixel(x, y).is_none_or(|p| p.a == 0) {
                        continue;
                    }
                    let adj = (x > 0 && mask[idx - 1])
                        || (x + 1 < self.width && mask[idx + 1])
                        || (y > 0 && mask[idx - w])
                        || (y + 1 < self.height && mask[idx + w]);
                    if adj {
                        next_edge.push((x, y, idx));
                    }
                }
            }
            if next_edge.is_empty() {
                break;
            }
            for (x, y, idx) in next_edge {
                mask[idx] = true;
                min_x = min_x.min(x);
                max_x = max_x.max(x);
                min_y = min_y.min(y);
                max_y = max_y.max(y);
            }
        }

        for py in min_y..=max_y {
            let row = py as usize * w;
            for px in min_x..=max_x {
                if mask[row + px as usize] {
                    let cur = self.pixel(px, py).unwrap_or(Rgba::TRANSPARENT);
                    let applied = if alpha_lock {
                        Rgba::new(fill_color.r, fill_color.g, fill_color.b, cur.a)
                    } else {
                        fill_color
                    };
                    self.set_pixel_unchecked(px, py, applied);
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

    /// Stamps a single dab centered at `(cx, cy)` respecting tip shape, blur/eraser/brush, `alpha_lock`, and `selection`.
    pub fn draw_dab(
        &mut self,
        cx: f32,
        cy: f32,
        brush: &BrushSettings,
        alpha_lock: bool,
        selection: Option<&SelectionMask>,
    ) -> Option<DirtyRect> {
        if brush.tip == BrushTip::Splatter && brush.mode == BrushMode::Brush && !brush.pixelated {
            let mut single = *brush;
            single.tip = BrushTip::Round;
            let spread = (brush.size * (0.45 + brush.tip_scatter * 1.4)).max(2.0);
            let mut dirty = self.draw_dab(cx, cy, &single, alpha_lock, selection);
            let seed = hash_dab_coords(cx, cy);
            for idx in 0..4_u32 {
                let h1 = mix_u32(seed ^ (idx.wrapping_mul(0x9E37_79B9)));
                let h2 = mix_u32(h1 ^ 0x85EB_CA6B);
                let ang = (h1 as f32 / u32::MAX as f32) * std::f32::consts::TAU;
                let rad = ((h2 & 0xFFFF) as f32 / 65535.0).sqrt() * spread;
                let sub_scale = 0.25 + ((h2 >> 16) as f32 / 65535.0) * 0.45;
                single.size = (brush.size * sub_scale).max(1.2);
                let dx = cx + ang.cos() * rad;
                let dy = cy + ang.sin() * rad;
                if let Some(r) = self.draw_dab(dx, dy, &single, alpha_lock, selection) {
                    dirty = Some(match dirty {
                        Some(p) => p.union(r),
                        None => r,
                    });
                }
            }
            return dirty;
        }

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

        if brush.mode == BrushMode::Blur {
            return self.apply_blur_dab(
                (x0, x1, y0, y1),
                (cx, cy),
                radius,
                opacity,
                alpha_lock,
                selection,
            );
        }

        let hardness = brush.hardness.clamp(0.0, 0.99);
        let inv_radius = 1.0 / radius;
        let inv_soft_span = 1.0 / (1.0 - hardness);
        let hard_radius = radius * hardness;
        let hard_radius_sq = hard_radius * hard_radius;
        let src_alpha_base = (f32::from(brush.color.a) / 255.0) * opacity;
        let (callig_sin, callig_cos) = (-brush.tip_angle_deg.to_radians()).sin_cos();
        let inv_roundness = 1.0 / brush.tip_roundness.clamp(0.15, 1.0);
        let is_calligraphy = !brush.pixelated && brush.tip == BrushTip::Calligraphy;
        let is_chalk = !brush.pixelated && brush.tip == BrushTip::Chalk;
        let dab_seed = hash_dab_coords(cx, cy);

        for py in y0..=y1 {
            let dy = (py as f32 + 0.5) - cy;
            let dy_sq = dy * dy;
            let row_offset = (py as u32 * self.width) as usize;

            for px in x0..=x1 {
                let sel_factor = if let Some(sel) = selection {
                    let ma = sel.alpha_at(px as u32, py as u32);
                    if ma == 0 {
                        continue;
                    }
                    f32::from(ma) / 255.0
                } else {
                    1.0
                };
                if !single_pixel {
                    let dx = (px as f32 + 0.5) - cx;
                    let eff_dist_sq = if is_calligraphy {
                        let lx = dx * callig_cos - dy * callig_sin;
                        let ly = (dx * callig_sin + dy * callig_cos) * inv_roundness;
                        lx * lx + ly * ly
                    } else {
                        dx * dx + dy_sq
                    };
                    if eff_dist_sq > radius_sq {
                        continue;
                    }
                    let mut falloff = if brush.pixelated || eff_dist_sq <= hard_radius_sq {
                        1.0
                    } else {
                        let norm = eff_dist_sq.sqrt() * inv_radius;
                        (1.0 - (norm - hardness) * inv_soft_span).clamp(0.0, 1.0)
                    } * sel_factor;
                    if is_chalk {
                        let g = chalk_grain(px as u32, py as u32, dab_seed);
                        if g < 0.12 {
                            continue;
                        }
                        falloff *= g;
                    }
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
                    let strength = opacity * sel_factor;
                    self.apply_dab_pixel(
                        row_offset + px as usize,
                        brush,
                        src_alpha_base,
                        sel_factor,
                        strength,
                        alpha_lock,
                    );
                }
            }
        }

        DirtyRect::from_inclusive_bounds(x0, y0, x1, y1, self.width, self.height)
    }

    fn apply_blur_dab(
        &mut self,
        (x0, x1, y0, y1): (i32, i32, i32, i32),
        (cx, cy): (f32, f32),
        radius: f32,
        opacity: f32,
        alpha_lock: bool,
        selection: Option<&SelectionMask>,
    ) -> Option<DirtyRect> {
        let sx0 = (x0 - 1).max(0);
        let sy0 = (y0 - 1).max(0);
        let sx1 = (x1 + 1).min(self.width as i32 - 1);
        let sy1 = (y1 + 1).min(self.height as i32 - 1);
        let sw = (sx1 - sx0 + 1) as usize;
        let sh = (sy1 - sy0 + 1) as usize;
        let mut snap = vec![[0u8; 4]; sw * sh];
        for row in 0..sh {
            let gy = (sy0 + row as i32) as u32;
            for col in 0..sw {
                let gx = (sx0 + col as i32) as u32;
                let p = self.pixel(gx, gy).unwrap_or(Rgba::TRANSPARENT);
                snap[row * sw + col] = [p.r, p.g, p.b, p.a];
            }
        }

        let r_sq = radius * radius;
        let inv_r = 1.0 / radius.max(0.5);
        for py in y0..=y1 {
            let dy = (py as f32 + 0.5) - cy;
            for px in x0..=x1 {
                let dx = (px as f32 + 0.5) - cx;
                let d_sq = dx * dx + dy * dy;
                if d_sq > r_sq {
                    continue;
                }
                let sel_f = if let Some(sel) = selection {
                    let ma = sel.alpha_at(px as u32, py as u32);
                    if ma == 0 {
                        continue;
                    }
                    f32::from(ma) / 255.0
                } else {
                    1.0
                };
                let falloff = (1.0 - d_sq.sqrt() * inv_r).clamp(0.0, 1.0) * sel_f;
                let t = (falloff * opacity * 0.75).clamp(0.0, 1.0);
                if t <= 0.0 {
                    continue;
                }

                let mut sum_r = 0.0_f32;
                let mut sum_g = 0.0_f32;
                let mut sum_b = 0.0_f32;
                let mut sum_a = 0.0_f32;
                let mut total_w = 0.0_f32;
                for ky in -1_i32..=1 {
                    let ly = (py + ky - sy0).clamp(0, sh as i32 - 1) as usize;
                    for kx in -1_i32..=1 {
                        let lx = (px + kx - sx0).clamp(0, sw as i32 - 1) as usize;
                        let w = match (kx.abs(), ky.abs()) {
                            (0, 0) => 4.0,
                            (1, 0) | (0, 1) => 2.0,
                            _ => 1.0,
                        };
                        let p = snap[ly * sw + lx];
                        let pa = f32::from(p[3]) / 255.0;
                        sum_r += f32::from(p[0]) * pa * w;
                        sum_g += f32::from(p[1]) * pa * w;
                        sum_b += f32::from(p[2]) * pa * w;
                        sum_a += f32::from(p[3]) * w;
                        total_w += w;
                    }
                }
                let avg_a = sum_a / total_w;
                let avg_a_norm = avg_a / 255.0;
                let (br, bg, bb) = if avg_a_norm > 1e-4 {
                    let inv = 1.0 / (total_w * avg_a_norm);
                    (sum_r * inv, sum_g * inv, sum_b * inv)
                } else {
                    (0.0, 0.0, 0.0)
                };

                let dst = self
                    .pixel(px as u32, py as u32)
                    .unwrap_or(Rgba::TRANSPARENT);
                let out_a = if alpha_lock {
                    f32::from(dst.a)
                } else {
                    f32::from(dst.a) + (avg_a - f32::from(dst.a)) * t
                };
                if out_a <= 0.5 {
                    self.set_pixel_unchecked(px as u32, py as u32, Rgba::TRANSPARENT);
                    continue;
                }
                let da = f32::from(dst.a) / 255.0;
                let ba = avg_a_norm;
                let pm_r = f32::from(dst.r) * da * (1.0 - t) + br * ba * t;
                let pm_g = f32::from(dst.g) * da * (1.0 - t) + bg * ba * t;
                let pm_b = f32::from(dst.b) * da * (1.0 - t) + bb * ba * t;
                let oa_norm = (da * (1.0 - t) + ba * t).max(1e-4);
                self.set_pixel_unchecked(
                    px as u32,
                    py as u32,
                    Rgba::new(
                        (pm_r / oa_norm).round().clamp(0.0, 255.0) as u8,
                        (pm_g / oa_norm).round().clamp(0.0, 255.0) as u8,
                        (pm_b / oa_norm).round().clamp(0.0, 255.0) as u8,
                        out_a.round().clamp(0.0, 255.0) as u8,
                    ),
                );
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
            BrushMode::Smudge | BrushMode::Blur => {}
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
        if brush.mode == BrushMode::Smudge {
            return self.draw_smudge_segment(from, to, brush, alpha_lock, selection);
        }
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

    fn draw_smudge_segment(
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
        if dist < 0.25 {
            return None;
        }
        let radius = (brush.size * 0.5).max(1.0);
        let r_sq = radius * radius;
        let opacity = brush.opacity.clamp(0.0, 1.0);
        if opacity <= 0.0 {
            return None;
        }

        let step_len = (brush.size * 0.18).clamp(0.75, 3.0);
        let steps = (dist / step_len).ceil().max(1.0) as u32;
        let sdx = dx / steps as f32;
        let sdy = dy / steps as f32;
        let max_x = self.width as i32 - 1;
        let max_y = self.height as i32 - 1;
        if max_x < 0 || max_y < 0 {
            return None;
        }

        let mut dirty: Option<DirtyRect> = None;
        let mut scratch = Vec::new();
        for s in 1..=steps {
            let t = s as f32 / steps as f32;
            let cx = x0 + dx * t;
            let cy = y0 + dy * t;
            let bx0 = ((cx - radius - 1.0).floor() as i32).clamp(0, max_x);
            let bx1 = ((cx + radius + 1.0).ceil() as i32).clamp(0, max_x);
            let by0 = ((cy - radius - 1.0).floor() as i32).clamp(0, max_y);
            let by1 = ((cy + radius + 1.0).ceil() as i32).clamp(0, max_y);
            if bx1 < bx0 || by1 < by0 {
                continue;
            }
            let src_x0 = (bx0 - sdx.abs().ceil() as i32 - 2).clamp(0, max_x);
            let src_y0 = (by0 - sdy.abs().ceil() as i32 - 2).clamp(0, max_y);
            let src_x1 = (bx1 + sdx.abs().ceil() as i32 + 2).clamp(0, max_x);
            let src_y1 = (by1 + sdy.abs().ceil() as i32 + 2).clamp(0, max_y);
            let sw = (src_x1 - src_x0 + 1) as usize;
            let sh = (src_y1 - src_y0 + 1) as usize;
            scratch.clear();
            scratch.resize(sw * sh, [0u8; 4]);
            for row in 0..sh {
                let gy = (src_y0 + row as i32) as u32;
                for col in 0..sw {
                    let gx = (src_x0 + col as i32) as u32;
                    let p = self.pixel(gx, gy).unwrap_or(Rgba::TRANSPARENT);
                    scratch[row * sw + col] = [p.r, p.g, p.b, p.a];
                }
            }

            let inv_r = 1.0 / radius;
            for py in by0..=by1 {
                let dy_c = (py as f32 + 0.5) - cy;
                for px in bx0..=bx1 {
                    let dx_c = (px as f32 + 0.5) - cx;
                    let d_sq = dx_c * dx_c + dy_c * dy_c;
                    if d_sq > r_sq {
                        continue;
                    }
                    let sel_f = if let Some(sel) = selection {
                        let ma = sel.alpha_at(px as u32, py as u32);
                        if ma == 0 {
                            continue;
                        }
                        f32::from(ma) / 255.0
                    } else {
                        1.0
                    };
                    let falloff = (1.0 - d_sq.sqrt() * inv_r).clamp(0.0, 1.0) * sel_f;
                    let mix = (falloff * opacity * 0.85).clamp(0.0, 0.92);
                    if mix <= 0.0 {
                        continue;
                    }

                    let sx = ((px as f32 - sdx).round() as i32).clamp(src_x0, src_x1) - src_x0;
                    let sy = ((py as f32 - sdy).round() as i32).clamp(src_y0, src_y1) - src_y0;
                    let sp = scratch[sy as usize * sw + sx as usize];
                    let dst = self
                        .pixel(px as u32, py as u32)
                        .unwrap_or(Rgba::TRANSPARENT);
                    if alpha_lock && dst.a == 0 {
                        continue;
                    }

                    let sa = f32::from(sp[3]) / 255.0;
                    let da = f32::from(dst.a) / 255.0;
                    let out_a_norm = da * (1.0 - mix) + sa * mix;
                    let out_a = if alpha_lock {
                        dst.a
                    } else {
                        (out_a_norm * 255.0).round().clamp(0.0, 255.0) as u8
                    };
                    if out_a == 0 || out_a_norm <= 1e-4 {
                        self.set_pixel_unchecked(px as u32, py as u32, Rgba::TRANSPARENT);
                        continue;
                    }
                    let r = (f32::from(dst.r) * da * (1.0 - mix) + f32::from(sp[0]) * sa * mix)
                        / out_a_norm;
                    let g = (f32::from(dst.g) * da * (1.0 - mix) + f32::from(sp[1]) * sa * mix)
                        / out_a_norm;
                    let b = (f32::from(dst.b) * da * (1.0 - mix) + f32::from(sp[2]) * sa * mix)
                        / out_a_norm;
                    self.set_pixel_unchecked(
                        px as u32,
                        py as u32,
                        Rgba::new(
                            r.round().clamp(0.0, 255.0) as u8,
                            g.round().clamp(0.0, 255.0) as u8,
                            b.round().clamp(0.0, 255.0) as u8,
                            out_a,
                        ),
                    );
                }
            }
            if let Some(r) =
                DirtyRect::from_inclusive_bounds(bx0, by0, bx1, by1, self.width, self.height)
            {
                dirty = Some(match dirty {
                    Some(prev) => prev.union(r),
                    None => r,
                });
            }
        }
        dirty
    }

    /// Draws a filled and/or outlined axis-aligned rectangle.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_shape_rect(
        &mut self,
        p0: (f32, f32),
        p1: (f32, f32),
        color: Rgba,
        opts: ShapeOptions,
        alpha_lock: bool,
        selection: Option<&SelectionMask>,
    ) -> Option<DirtyRect> {
        let min_x = p0.0.min(p1.0);
        let max_x = p0.0.max(p1.0);
        let min_y = p0.1.min(p1.1);
        let max_y = p0.1.max(p1.1);
        let sw = if opts.stroke {
            opts.stroke_width.max(1.0)
        } else {
            0.0
        };
        let half_sw = sw * 0.5;
        let x0 = ((min_x - half_sw - 1.0).floor() as i32).clamp(0, self.width as i32 - 1);
        let x1 = ((max_x + half_sw + 1.0).ceil() as i32).clamp(0, self.width as i32 - 1);
        let y0 = ((min_y - half_sw - 1.0).floor() as i32).clamp(0, self.height as i32 - 1);
        let y1 = ((max_y + half_sw + 1.0).ceil() as i32).clamp(0, self.height as i32 - 1);
        if x1 < x0 || y1 < y0 || color.a == 0 {
            return None;
        }

        let src_a = f32::from(color.a) / 255.0;
        let w = self.width as usize;
        for py in y0..=y1 {
            let cy = py as f32 + 0.5;
            for px in x0..=x1 {
                let cx = px as f32 + 0.5;
                let sel_f = selection_factor(selection, px as u32, py as u32);
                if sel_f <= 0.0 {
                    continue;
                }
                let inside = cx >= min_x && cx <= max_x && cy >= min_y && cy <= max_y;
                let edge_dist = (cx - min_x)
                    .abs()
                    .min((max_x - cx).abs())
                    .min((cy - min_y).abs())
                    .min((max_y - cy).abs());
                let near_edge = (opts.stroke
                    && cx >= min_x - half_sw
                    && cx <= max_x + half_sw
                    && cy >= min_y - half_sw
                    && cy <= max_y + half_sw)
                    && (edge_dist <= half_sw || !inside);
                let hit = (opts.fill && inside) || near_edge;
                if !hit {
                    continue;
                }
                let idx = (py as usize * w + px as usize) * 4;
                let dst_a = self.pixels[idx + 3];
                if alpha_lock && dst_a == 0 {
                    continue;
                }
                blend_pixel_with_mode(
                    &mut self.pixels[idx..idx + 4],
                    color.r,
                    color.g,
                    color.b,
                    src_a * sel_f,
                    BlendMode::Normal,
                );
                if alpha_lock {
                    self.pixels[idx + 3] = dst_a;
                }
            }
        }
        DirtyRect::from_inclusive_bounds(x0, y0, x1, y1, self.width, self.height)
    }

    /// Draws a filled and/or outlined ellipse bounded by `p0..=p1`.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_shape_ellipse(
        &mut self,
        p0: (f32, f32),
        p1: (f32, f32),
        color: Rgba,
        opts: ShapeOptions,
        alpha_lock: bool,
        selection: Option<&SelectionMask>,
    ) -> Option<DirtyRect> {
        let cx = (p0.0 + p1.0) * 0.5;
        let cy = (p0.1 + p1.1) * 0.5;
        let rx = ((p1.0 - p0.0).abs() * 0.5).max(1.0);
        let ry = ((p1.1 - p0.1).abs() * 0.5).max(1.0);
        let half_sw = if opts.stroke {
            opts.stroke_width.max(1.0) * 0.5
        } else {
            0.0
        };
        let x0 = ((cx - rx - half_sw - 1.0).floor() as i32).clamp(0, self.width as i32 - 1);
        let x1 = ((cx + rx + half_sw + 1.0).ceil() as i32).clamp(0, self.width as i32 - 1);
        let y0 = ((cy - ry - half_sw - 1.0).floor() as i32).clamp(0, self.height as i32 - 1);
        let y1 = ((cy + ry + half_sw + 1.0).ceil() as i32).clamp(0, self.height as i32 - 1);
        if x1 < x0 || y1 < y0 || color.a == 0 {
            return None;
        }

        let src_a = f32::from(color.a) / 255.0;
        let w = self.width as usize;
        for py in y0..=y1 {
            let py_f = py as f32 + 0.5 - cy;
            for px in x0..=x1 {
                let px_f = px as f32 + 0.5 - cx;
                let sel_f = selection_factor(selection, px as u32, py as u32);
                if sel_f <= 0.0 {
                    continue;
                }
                let q = (px_f / rx) * (px_f / rx) + (py_f / ry) * (py_f / ry);
                let q_root = q.sqrt();
                // Approximate Euclidean distance to ellipse perimeter
                let grad = ((2.0 * px_f / (rx * rx)).powi(2) + (2.0 * py_f / (ry * ry)).powi(2))
                    .sqrt()
                    .max(1e-4);
                let approx_dist = (q - 1.0).abs() / grad;
                let hit = (opts.fill && q_root <= 1.0)
                    || (opts.stroke && approx_dist <= half_sw.max(0.6));
                if !hit {
                    continue;
                }
                let idx = (py as usize * w + px as usize) * 4;
                let dst_a = self.pixels[idx + 3];
                if alpha_lock && dst_a == 0 {
                    continue;
                }
                blend_pixel_with_mode(
                    &mut self.pixels[idx..idx + 4],
                    color.r,
                    color.g,
                    color.b,
                    src_a * sel_f,
                    BlendMode::Normal,
                );
                if alpha_lock {
                    self.pixels[idx + 3] = dst_a;
                }
            }
        }
        DirtyRect::from_inclusive_bounds(x0, y0, x1, y1, self.width, self.height)
    }

    /// Draws a filled and/or stroked closed polygon.
    pub fn draw_polygon(
        &mut self,
        points: &[(f32, f32)],
        color: Rgba,
        opts: ShapeOptions,
        alpha_lock: bool,
        selection: Option<&SelectionMask>,
    ) -> Option<DirtyRect> {
        if points.len() < 2 || color.a == 0 {
            return None;
        }
        let mut dirty: Option<DirtyRect> = None;
        if opts.fill && points.len() >= 3 {
            let mut min_xf = f32::INFINITY;
            let mut max_xf = f32::NEG_INFINITY;
            let mut min_yf = f32::INFINITY;
            let mut max_yf = f32::NEG_INFINITY;
            for &(x, y) in points {
                min_xf = min_xf.min(x);
                max_xf = max_xf.max(x);
                min_yf = min_yf.min(y);
                max_yf = max_yf.max(y);
            }
            if let Some(bounds) = DirtyRect::from_inclusive_bounds(
                min_xf.floor() as i32,
                min_yf.floor() as i32,
                max_xf.ceil() as i32,
                max_yf.ceil() as i32,
                self.width,
                self.height,
            ) {
                let src_a = f32::from(color.a) / 255.0;
                let w = self.width as usize;
                let mut nodes = Vec::with_capacity(16);
                for py in bounds.y..(bounds.y + bounds.height) {
                    let sy = py as f32 + 0.5;
                    nodes.clear();
                    let mut j = points.len() - 1;
                    for i in 0..points.len() {
                        let (xi, yi) = points[i];
                        let (xj, yj) = points[j];
                        if (yi < sy && yj >= sy) || (yj < sy && yi >= sy) {
                            nodes.push(xi + (sy - yi) / (yj - yi) * (xj - xi));
                        }
                        j = i;
                    }
                    nodes.sort_by(f32::total_cmp);
                    let (pairs, _) = nodes.as_chunks::<2>();
                    for pair in pairs {
                        let xs = (pair[0].floor().max(0.0) as u32).min(self.width);
                        let xe = (pair[1].ceil().max(0.0) as u32).min(self.width);
                        for px in xs..xe {
                            let sel_f = selection_factor(selection, px, py);
                            if sel_f <= 0.0 {
                                continue;
                            }
                            let idx = (py as usize * w + px as usize) * 4;
                            let dst_a = self.pixels[idx + 3];
                            if alpha_lock && dst_a == 0 {
                                continue;
                            }
                            blend_pixel_with_mode(
                                &mut self.pixels[idx..idx + 4],
                                color.r,
                                color.g,
                                color.b,
                                src_a * sel_f,
                                BlendMode::Normal,
                            );
                            if alpha_lock {
                                self.pixels[idx + 3] = dst_a;
                            }
                        }
                    }
                }
                dirty = Some(bounds);
            }
        }
        if opts.stroke {
            let stroke_brush = BrushSettings {
                mode: BrushMode::Brush,
                color,
                size: opts.stroke_width.max(1.0),
                opacity: 1.0,
                hardness: 0.92,
                ..BrushSettings::default()
            };
            for i in 0..points.len() {
                let a = points[i];
                let b = points[(i + 1) % points.len()];
                if let Some(r) =
                    self.draw_stroke_segment(a, b, &stroke_brush, alpha_lock, selection)
                {
                    dirty = Some(match dirty {
                        Some(p) => p.union(r),
                        None => r,
                    });
                }
            }
        }
        dirty
    }

    /// Rasterizes a cubic Bézier curve from `p0` to `p1` with control points `c1`, `c2`.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_bezier_curve(
        &mut self,
        p0: (f32, f32),
        c1: (f32, f32),
        c2: (f32, f32),
        p1: (f32, f32),
        brush: &BrushSettings,
        alpha_lock: bool,
        selection: Option<&SelectionMask>,
    ) -> Option<DirtyRect> {
        self.draw_polybezier(&[p0, c1, c2, p1], brush, alpha_lock, selection)
    }

    /// Rasterizes a smooth Bézier / spline curve through or controlled by an arbitrary list of points.
    pub fn draw_polybezier(
        &mut self,
        points: &[(f32, f32)],
        brush: &BrushSettings,
        alpha_lock: bool,
        selection: Option<&SelectionMask>,
    ) -> Option<DirtyRect> {
        let sampled = sample_spline_points(points);
        if sampled.len() < 2 {
            return None;
        }
        let mut dirty: Option<DirtyRect> = None;
        for pair in sampled.windows(2) {
            if let Some(r) =
                self.draw_stroke_segment(pair[0], pair[1], brush, alpha_lock, selection)
            {
                dirty = Some(match dirty {
                    Some(d) => d.union(r),
                    None => r,
                });
            }
        }
        dirty
    }

    /// Rasterizes a Photoshop-style piecewise cubic Bézier path (`nodes`, optionally `closed`).
    #[allow(clippy::too_many_arguments)]
    pub fn draw_bezier_path(
        &mut self,
        nodes: &[BezierNode],
        closed: bool,
        opts: ShapeOptions,
        brush: &BrushSettings,
        alpha_lock: bool,
        selection: Option<&SelectionMask>,
    ) -> Option<DirtyRect> {
        let sampled = sample_bezier_path(nodes, closed);
        if sampled.len() < 2 {
            return None;
        }
        let mut dirty: Option<DirtyRect> = None;
        let mut combine = |r: Option<DirtyRect>| {
            if let Some(d) = r {
                dirty = Some(match dirty {
                    Some(prev) => prev.union(d),
                    None => d,
                });
            }
        };
        if closed && opts.fill && sampled.len() >= 3 {
            let fill_opts = ShapeOptions {
                fill: true,
                stroke: false,
                stroke_width: opts.stroke_width,
            };
            combine(self.draw_polygon(&sampled, brush.color, fill_opts, alpha_lock, selection));
        }
        if opts.stroke || !closed {
            for pair in sampled.windows(2) {
                combine(self.draw_stroke_segment(pair[0], pair[1], brush, alpha_lock, selection));
            }
        }
        dirty
    }

    /// Renders a smooth Linear or Radial gradient between `c0` and `c1` across `selection` (or full canvas).
    #[allow(clippy::too_many_arguments)]
    pub fn draw_gradient(
        &mut self,
        start: (f32, f32),
        end: (f32, f32),
        c0: Rgba,
        c1: Rgba,
        kind: GradientKind,
        alpha_lock: bool,
        selection: Option<&SelectionMask>,
    ) -> Option<DirtyRect> {
        let bounds = selection.map_or_else(|| self.full_rect(), |s| s.bounds);
        let dx = end.0 - start.0;
        let dy = end.1 - start.1;
        let len_sq = dx * dx + dy * dy;
        let len = len_sq.sqrt().max(1.0);
        let w = self.width as usize;

        for py in bounds.y..(bounds.y + bounds.height) {
            let py_f = py as f32 + 0.5;
            for px in bounds.x..(bounds.x + bounds.width) {
                let sel_f = selection_factor(selection, px, py);
                if sel_f <= 0.0 {
                    continue;
                }
                let px_f = px as f32 + 0.5;
                let t = match kind {
                    GradientKind::Linear => {
                        if len_sq < 1e-4 {
                            0.0
                        } else {
                            (((px_f - start.0) * dx + (py_f - start.1) * dy) / len_sq)
                                .clamp(0.0, 1.0)
                        }
                    }
                    GradientKind::Radial => {
                        (((px_f - start.0).powi(2) + (py_f - start.1).powi(2)).sqrt() / len)
                            .clamp(0.0, 1.0)
                    }
                };
                let r = (f32::from(c0.r) + (f32::from(c1.r) - f32::from(c0.r)) * t)
                    .round()
                    .clamp(0.0, 255.0) as u8;
                let g = (f32::from(c0.g) + (f32::from(c1.g) - f32::from(c0.g)) * t)
                    .round()
                    .clamp(0.0, 255.0) as u8;
                let b = (f32::from(c0.b) + (f32::from(c1.b) - f32::from(c0.b)) * t)
                    .round()
                    .clamp(0.0, 255.0) as u8;
                let a = ((f32::from(c0.a) + (f32::from(c1.a) - f32::from(c0.a)) * t) / 255.0)
                    .clamp(0.0, 1.0)
                    * sel_f;
                if a <= 0.0 {
                    continue;
                }
                let idx = (py as usize * w + px as usize) * 4;
                let dst_a = self.pixels[idx + 3];
                if alpha_lock && dst_a == 0 {
                    continue;
                }
                blend_pixel_with_mode(
                    &mut self.pixels[idx..idx + 4],
                    r,
                    g,
                    b,
                    a,
                    BlendMode::Normal,
                );
                if alpha_lock {
                    self.pixels[idx + 3] = dst_a;
                }
            }
        }
        Some(bounds)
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

    /// Source-atop clipping composite: blends `src` over `self` restricted strictly to `self`'s existing alpha.
    pub fn composite_clipped_with_mode(&mut self, src: &Self, opacity: f32, blend_mode: BlendMode) {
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
            if dst_px[3] == 0 || src_px[3] == 0 {
                continue;
            }
            let src_a = (f32::from(src_px[3]) / 255.0) * opacity;
            blend_pixel_clipped(dst_px, src_px[0], src_px[1], src_px[2], src_a, blend_mode);
        }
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

    /// Fills only the pixels within `rect` with `color`.
    pub fn fill_region(&mut self, rect: DirtyRect, color: Rgba) {
        let row_bytes = (rect.width as usize) * 4;
        for row in 0..rect.height {
            let y = (rect.y + row) as usize;
            let start = (y * self.width as usize + rect.x as usize) * 4;
            let end = start + row_bytes;
            let (chunks, _) = self.pixels[start..end].as_chunks_mut::<4>();
            for px in chunks {
                *px = [color.r, color.g, color.b, color.a];
            }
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

    /// Composites an axis-aligned rectangular patch `(src_origin, size)` from `src` onto `self`
    /// at `dst_origin`, supporting normal or source-atop `clipped` compositing.
    #[allow(clippy::too_many_arguments)]
    pub fn composite_aligned_rect(
        &mut self,
        dst_origin: (u32, u32),
        src: &Self,
        src_origin: (u32, u32),
        size: (u32, u32),
        opacity: f32,
        tint: Option<[u8; 3]>,
        blend_mode: BlendMode,
        clipped: bool,
    ) {
        let opacity = opacity.clamp(0.0, 1.0);
        if opacity <= 0.0 || size.0 == 0 || size.1 == 0 {
            return;
        }
        if dst_origin.0 + size.0 > self.width
            || dst_origin.1 + size.1 > self.height
            || src_origin.0 + size.0 > src.width
            || src_origin.1 + size.1 > src.height
        {
            return;
        }

        let fast_opaque_copy =
            !clipped && tint.is_none() && blend_mode == BlendMode::Normal && opacity >= 0.999;
        let row_bytes = (size.0 as usize) * 4;
        for row in 0..size.1 {
            let dy = (dst_origin.1 + row) as usize;
            let sy = (src_origin.1 + row) as usize;
            let d_start = (dy * self.width as usize + dst_origin.0 as usize) * 4;
            let s_start = (sy * src.width as usize + src_origin.0 as usize) * 4;

            let (dst_chunks, _) = self.pixels[d_start..d_start + row_bytes].as_chunks_mut::<4>();
            let (src_chunks, _) = src.pixels[s_start..s_start + row_bytes].as_chunks::<4>();
            for (dst_px, src_px) in dst_chunks.iter_mut().zip(src_chunks.iter()) {
                if src_px[3] == 0 {
                    continue;
                }
                if clipped {
                    if dst_px[3] == 0 {
                        continue;
                    }
                    let src_a = (f32::from(src_px[3]) / 255.0) * opacity;
                    blend_pixel_clipped(dst_px, src_px[0], src_px[1], src_px[2], src_a, blend_mode);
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

    /// Alpha-composites only the pixels within `rect` from `src` over `self`.
    pub fn composite_region_over(
        &mut self,
        src: &Self,
        rect: DirtyRect,
        opacity: f32,
        tint: Option<[u8; 3]>,
        blend_mode: BlendMode,
    ) {
        self.composite_aligned_rect(
            (rect.x, rect.y),
            src,
            (rect.x, rect.y),
            (rect.width, rect.height),
            opacity,
            tint,
            blend_mode,
            false,
        );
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

/// Samples a Photoshop-style piecewise cubic Bézier path (`nodes`, optionally `closed`).
#[must_use]
pub fn sample_bezier_path(nodes: &[BezierNode], closed: bool) -> Vec<(f32, f32)> {
    if nodes.is_empty() {
        return Vec::new();
    }
    if nodes.len() == 1 {
        return vec![nodes[0].pos];
    }
    let seg_count = if closed { nodes.len() } else { nodes.len() - 1 };
    let mut out = Vec::with_capacity(seg_count * 24 + 1);
    out.push(nodes[0].pos);
    for i in 0..seg_count {
        let a = nodes[i];
        let b = nodes[(i + 1) % nodes.len()];
        let straight = a.out_offset.0.abs() < 1e-3
            && a.out_offset.1.abs() < 1e-3
            && b.in_offset.0.abs() < 1e-3
            && b.in_offset.1.abs() < 1e-3;
        if straight {
            out.push(b.pos);
        } else {
            let p0 = a.pos;
            let c1 = a.out_handle();
            let c2 = b.in_handle();
            let p1 = b.pos;
            const SUBSTEPS: usize = 28;
            for step in 1..=SUBSTEPS {
                let t = step as f32 / SUBSTEPS as f32;
                let u = 1.0 - t;
                let u2 = u * u;
                let t2 = t * t;
                out.push((
                    u2 * u * p0.0 + 3.0 * u2 * t * c1.0 + 3.0 * u * t2 * c2.0 + t2 * t * p1.0,
                    u2 * u * p0.1 + 3.0 * u2 * t * c1.1 + 3.0 * u * t2 * c2.1 + t2 * t * p1.1,
                ));
            }
        }
    }
    out
}

/// Samples a smooth polyline for 2-point lines, 3-point quadratic Bézier, 4-point cubic Bézier,
/// or N-point Catmull-Rom splines (passing smoothly through every point for 5+ clicks).
#[must_use]
pub fn sample_spline_points(points: &[(f32, f32)]) -> Vec<(f32, f32)> {
    match points.len() {
        0 | 1 => points.to_vec(),
        2 => points.to_vec(),
        3 => {
            let (p0, p1, p2) = (points[0], points[1], points[2]);
            let mut out = Vec::with_capacity(33);
            for step in 0..=32 {
                let t = step as f32 / 32.0;
                let u = 1.0 - t;
                out.push((
                    u * u * p0.0 + 2.0 * u * t * p1.0 + t * t * p2.0,
                    u * u * p0.1 + 2.0 * u * t * p1.1 + t * t * p2.1,
                ));
            }
            out
        }
        4 => {
            let (p0, c1, c2, p1) = (points[0], points[1], points[2], points[3]);
            let mut out = Vec::with_capacity(41);
            for step in 0..=40 {
                let t = step as f32 / 40.0;
                let u = 1.0 - t;
                let u2 = u * u;
                let t2 = t * t;
                out.push((
                    u2 * u * p0.0 + 3.0 * u2 * t * c1.0 + 3.0 * u * t2 * c2.0 + t2 * t * p1.0,
                    u2 * u * p0.1 + 3.0 * u2 * t * c1.1 + 3.0 * u * t2 * c2.1 + t2 * t * p1.1,
                ));
            }
            out
        }
        n => {
            const SUBSTEPS: usize = 16;
            let mut out = Vec::with_capacity((n - 1) * SUBSTEPS + 1);
            out.push(points[0]);
            for i in 0..(n - 1) {
                let p0 = if i == 0 { points[0] } else { points[i - 1] };
                let p1 = points[i];
                let p2 = points[i + 1];
                let p3 = if i + 2 < n {
                    points[i + 2]
                } else {
                    points[n - 1]
                };
                for step in 1..=SUBSTEPS {
                    let t = step as f32 / SUBSTEPS as f32;
                    let t2 = t * t;
                    let t3 = t2 * t;
                    let x = 0.5
                        * ((2.0 * p1.0)
                            + (-p0.0 + p2.0) * t
                            + (2.0 * p0.0 - 5.0 * p1.0 + 4.0 * p2.0 - p3.0) * t2
                            + (-p0.0 + 3.0 * p1.0 - 3.0 * p2.0 + p3.0) * t3);
                    let y = 0.5
                        * ((2.0 * p1.1)
                            + (-p0.1 + p2.1) * t
                            + (2.0 * p0.1 - 5.0 * p1.1 + 4.0 * p2.1 - p3.1) * t2
                            + (-p0.1 + 3.0 * p1.1 - 3.0 * p2.1 + p3.1) * t3);
                    out.push((x, y));
                }
            }
            out
        }
    }
}

fn blend_pixel_clipped(
    dst: &mut [u8],
    src_r: u8,
    src_g: u8,
    src_b: u8,
    src_a: f32,
    mode: BlendMode,
) {
    if dst[3] == 0 || src_a <= 0.0 {
        return;
    }
    let sr = f32::from(src_r) / 255.0;
    let sg = f32::from(src_g) / 255.0;
    let sb = f32::from(src_b) / 255.0;
    let mix_channel = |c: u8, s: f32| -> u8 {
        let d = f32::from(c) / 255.0;
        let blended = mode.blend_channel(s, d);
        let out = d * (1.0 - src_a) + blended * src_a;
        (out * 255.0).round().clamp(0.0, 255.0) as u8
    };
    dst[0] = mix_channel(dst[0], sr);
    dst[1] = mix_channel(dst[1], sg);
    dst[2] = mix_channel(dst[2], sb);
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

#[inline]
fn selection_factor(selection: Option<&SelectionMask>, x: u32, y: u32) -> f32 {
    match selection {
        Some(sel) => f32::from(sel.alpha_at(x, y)) / 255.0,
        None => 1.0,
    }
}

#[inline]
fn mix_u32(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7FEB_352D);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846C_A68B);
    x ^ (x >> 16)
}

#[inline]
fn hash_dab_coords(cx: f32, cy: f32) -> u32 {
    let xi = (cx * 4.0).round() as i32 as u32;
    let yi = (cy * 4.0).round() as i32 as u32;
    mix_u32(xi.wrapping_mul(374_761_393) ^ yi.wrapping_mul(668_265_263))
}

#[inline]
fn chalk_grain(x: u32, y: u32, _seed: u32) -> f32 {
    let coarse = (mix_u32((x / 2).wrapping_mul(374_761_393) ^ (y / 2).wrapping_mul(668_265_263))
        & 0xFF) as f32
        / 255.0;
    let fine = (mix_u32(x.wrapping_mul(1_597_334_677) ^ y.wrapping_mul(3_812_015_801)) & 0xFF)
        as f32
        / 255.0;
    let tooth = coarse * 0.65 + fine * 0.35;
    (tooth * 1.12 - 0.08).clamp(0.0, 1.0)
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

    #[test]
    fn smudge_blur_tips_shapes_gradient_and_advanced_fill_work() {
        let mut buf = CanvasBuffer::new(40, 40);
        // Flood fill expand closes 1px border gap when fill tolerance + expand=1
        let outline = ShapeOptions {
            fill: false,
            stroke: true,
            stroke_width: 2.0,
        };
        buf.draw_shape_rect(
            (4.0, 4.0),
            (20.0, 20.0),
            Rgba::new(0, 0, 0, 255),
            outline,
            false,
            None,
        );
        let filled = buf.flood_fill_advanced(
            12,
            12,
            Rgba::new(80, 180, 255, 255),
            16,
            1,
            None,
            false,
            None,
        );
        assert!(filled.is_some());
        assert_eq!(buf.pixel(12, 12).unwrap().b, 255);

        // Ellipse + polygon + bezier
        buf.draw_shape_ellipse(
            (22.0, 4.0),
            (36.0, 18.0),
            Rgba::new(240, 60, 80, 255),
            ShapeOptions {
                fill: true,
                stroke: false,
                stroke_width: 2.0,
            },
            false,
            None,
        );
        assert_eq!(buf.pixel(29, 11).unwrap().r, 240);

        // Gradient linear
        let mut grad = CanvasBuffer::new(20, 10);
        grad.draw_gradient(
            (0.0, 5.0),
            (20.0, 5.0),
            Rgba::new(255, 0, 0, 255),
            Rgba::new(0, 0, 255, 255),
            GradientKind::Linear,
            false,
            None,
        );
        assert!(grad.pixel(1, 5).unwrap().r > 200);
        assert!(grad.pixel(18, 5).unwrap().b > 200);

        // Smudge drags red ink into transparent region
        let smudge = BrushSettings {
            mode: BrushMode::Smudge,
            size: 6.0,
            opacity: 0.9,
            ..BrushSettings::default()
        };
        grad.draw_stroke_segment((1.0, 5.0), (18.0, 5.0), &smudge, false, None);
        assert!(grad.pixel(10, 5).unwrap().r > 50);

        // Blur softens hard edge
        let blur = BrushSettings {
            mode: BrushMode::Blur,
            size: 8.0,
            opacity: 1.0,
            ..BrushSettings::default()
        };
        let before_r = buf.pixel(20, 12).unwrap().r;
        buf.draw_dab(20.0, 12.0, &blur, false, None);
        let after_r = buf.pixel(20, 12).unwrap().r;
        assert_ne!(before_r, after_r);

        // Calligraphy & Chalk tips paint pixels
        let mut cal_buf = CanvasBuffer::new(20, 20);
        let callig = BrushSettings {
            tip: BrushTip::Calligraphy,
            tip_angle_deg: -45.0,
            tip_roundness: 0.3,
            size: 12.0,
            color: Rgba::new(10, 20, 30, 255),
            ..BrushSettings::default()
        };
        assert!(cal_buf.draw_dab(10.0, 10.0, &callig, false, None).is_some());
    }

    #[test]
    fn bezier_path_handles_curves_corners_and_closed_fill() {
        // Straight corners produce direct vertex count without bloat
        let tri = [
            BezierNode::corner((4.0, 4.0)),
            BezierNode::corner((20.0, 4.0)),
            BezierNode::corner((12.0, 20.0)),
        ];
        let straight_pts = sample_bezier_path(&tri, true);
        assert_eq!(straight_pts.len(), 4);

        // Pulling handles produces curved interpolation + closed fill paints interior
        let mut curved = tri;
        curved[0].out_offset = (0.0, 8.0);
        curved[1].in_offset = (0.0, 8.0);
        let curved_pts = sample_bezier_path(&curved, true);
        assert!(curved_pts.len() > 10);

        let mut buf = CanvasBuffer::new(28, 28);
        let brush = BrushSettings {
            size: 2.0,
            color: Rgba::new(220, 40, 120, 255),
            ..BrushSettings::default()
        };
        let opts = ShapeOptions {
            fill: true,
            stroke: true,
            stroke_width: 2.0,
        };
        assert!(
            buf.draw_bezier_path(&tri, true, opts, &brush, false, None)
                .is_some()
        );
        assert_eq!(buf.pixel(12, 10).unwrap().r, 220);
    }

    #[test]
    fn brush_presets_have_varied_tips_and_pressure_profiles() {
        let mut fine = BrushSettings::default();
        BrushPreset::Fineliner.apply(&mut fine);
        let mut ink = BrushSettings::default();
        BrushPreset::InkPen.apply(&mut ink);
        let mut marker = BrushSettings::default();
        BrushPreset::Marker.apply(&mut marker);
        let mut air = BrushSettings::default();
        BrushPreset::SoftAirbrush.apply(&mut air);
        let mut pixel = BrushSettings::default();
        BrushPreset::Pixel.apply(&mut pixel);

        assert!(!fine.pressure_size && !fine.pressure_opacity);
        assert!(ink.pressure_size && !ink.pressure_opacity);
        assert!(!marker.pressure_size && marker.pressure_opacity);
        assert_eq!(marker.tip, BrushTip::Calligraphy);
        assert!(air.pressure_opacity && air.pressure_hardness);
        assert!(pixel.pixelated && !pixel.pressure_size && !pixel.pressure_opacity);
        assert_eq!(BrushPreset::ALL.len(), 8);
    }
}
