//! Raster RGBA pixel buffer and brush stamping primitives.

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
}

/// Painting tool mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BrushMode {
    #[default]
    Brush,
    Eraser,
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
            size: 8.0,
            opacity: 1.0,
            hardness: 0.75,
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

    /// Stamps a single circular dab centered at `(cx, cy)`.
    pub fn draw_dab(&mut self, cx: f32, cy: f32, brush: &BrushSettings) {
        let radius = (brush.size * 0.5).max(0.5);
        let max_x = (self.width as i32) - 1;
        let max_y = (self.height as i32) - 1;
        if max_x < 0 || max_y < 0 {
            return;
        }

        let x0 = ((cx - radius - 1.0).floor() as i32).clamp(0, max_x);
        let x1 = ((cx + radius + 1.0).ceil() as i32).clamp(0, max_x);
        let y0 = ((cy - radius - 1.0).floor() as i32).clamp(0, max_y);
        let y1 = ((cy + radius + 1.0).ceil() as i32).clamp(0, max_y);

        let opacity = brush.opacity.clamp(0.0, 1.0);
        let hardness = brush.hardness.clamp(0.0, 0.99);

        for py in y0..=y1 {
            for px in x0..=x1 {
                let dx = (px as f32 + 0.5) - cx;
                let dy = (py as f32 + 0.5) - cy;
                let dist = (dx * dx + dy * dy).sqrt();
                if dist > radius {
                    continue;
                }

                let norm = dist / radius;
                let falloff = if norm <= hardness {
                    1.0
                } else {
                    1.0 - ((norm - hardness) / (1.0 - hardness)).clamp(0.0, 1.0)
                };
                let strength = falloff * opacity;
                if strength <= 0.0 {
                    continue;
                }

                let idx = ((py as u32 * self.width + px as u32) as usize) * 4;
                match brush.mode {
                    BrushMode::Brush => {
                        let src_a = (f32::from(brush.color.a) / 255.0) * strength;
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
    }

    /// Draws an interpolated stroke segment from `(x0, y0)` to `(x1, y1)`.
    pub fn draw_stroke_segment(
        &mut self,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        brush: &BrushSettings,
    ) {
        let dx = x1 - x0;
        let dy = y1 - y0;
        let dist = (dx * dx + dy * dy).sqrt();
        let step = (brush.size * 0.25).max(1.0);
        let steps = (dist / step).ceil().max(1.0) as u32;

        for i in 0..=steps {
            let t = (i as f32) / (steps as f32);
            self.draw_dab(x0 + dx * t, y0 + dy * t, brush);
        }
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
        buf.draw_stroke_segment(8.0, 16.0, 24.0, 16.0, &brush);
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
    fn composite_over_applies_tint_and_opacity() {
        let mut dst = CanvasBuffer::filled(4, 4, Rgba::WHITE);
        let mut src = CanvasBuffer::new(4, 4);
        src.fill(Rgba::BLACK);
        dst.composite_over(&src, 0.5, Some([255, 0, 0]));
        let px = dst.pixel(0, 0).expect("pixel inside canvas");
        assert_eq!(px.r, 255);
        assert!(px.g < 140);
        assert!(px.b < 140);
    }
}
