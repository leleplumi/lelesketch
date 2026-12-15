//! Destructive raster adjustments and filters with non-destructive live preview support.

use crate::canvas::{CanvasBuffer, DirtyRect, Rgba};
use crate::selection::SelectionMask;

/// Placement of an [`FilterOp::AutoOutline`] relative to existing opaque shapes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OutlinePosition {
    #[default]
    Outside,
    Center,
    Inside,
}

impl OutlinePosition {
    pub const ALL: [Self; 3] = [Self::Outside, Self::Center, Self::Inside];
}

/// Parameters for reversible raster layer adjustments and filters.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FilterOp {
    /// Hue (`-180.0..=180.0`), Saturation (`-100.0..=100.0`), and Lightness (`-100.0..=100.0`).
    AdjustHsl {
        hue_deg: f32,
        saturation: f32,
        lightness: f32,
    },
    /// Brightness (`-100.0..=100.0`) and Contrast (`-100.0..=100.0`).
    BrightnessContrast { brightness: f32, contrast: f32 },
    /// Separable Gaussian blur (`radius` in pixels, `0.5..=24.0`).
    GaussianBlur { radius: f32 },
    /// Inverts RGB channels while preserving alpha.
    InvertColors,
    /// Generates an outline around/over opaque shapes (`width` in pixels).
    AutoOutline {
        width: u32,
        color: Rgba,
        pixelated: bool,
        position: OutlinePosition,
    },
}

/// Applies `op` to a cloned copy of `src`, returning `(result, dirty_rect)`.
///
/// Honors `selection` (soft feathered masks) and `alpha_lock`.
#[must_use]
pub fn apply_filter_to_buffer(
    src: &CanvasBuffer,
    op: FilterOp,
    alpha_lock: bool,
    selection: Option<&SelectionMask>,
) -> (CanvasBuffer, Option<DirtyRect>) {
    let w = src.width();
    let h = src.height();
    let bounds = selection.map_or_else(|| src.full_rect(), |s| s.bounds);
    let mut dst = src.clone();

    match op {
        FilterOp::AdjustHsl {
            hue_deg,
            saturation,
            lightness,
        } => {
            apply_per_pixel(&mut dst, src, bounds, selection, |r, g, b, a| {
                if a == 0 {
                    return [r, g, b, a];
                }
                let (mut hh, mut ss, mut ll) = rgb_to_hsl(r, g, b);
                hh = (hh + hue_deg / 360.0).rem_euclid(1.0);
                let sat_delta = saturation / 100.0;
                ss = if sat_delta >= 0.0 {
                    ss + (1.0 - ss) * sat_delta
                } else {
                    ss * (1.0 + sat_delta)
                };
                let lit_delta = lightness / 100.0;
                ll = if lit_delta >= 0.0 {
                    ll + (1.0 - ll) * lit_delta
                } else {
                    ll * (1.0 + lit_delta)
                };
                let (nr, ng, nb) = hsl_to_rgb(hh, ss.clamp(0.0, 1.0), ll.clamp(0.0, 1.0));
                [nr, ng, nb, a]
            });
        }
        FilterOp::BrightnessContrast {
            brightness,
            contrast,
        } => {
            let bright_off = brightness / 100.0;
            let c_norm = contrast.clamp(-100.0, 100.0) / 100.0;
            let c_factor = if c_norm >= 0.0 {
                1.0 / (1.0 - c_norm * 0.92)
            } else {
                1.0 + c_norm
            };
            apply_per_pixel(&mut dst, src, bounds, selection, |r, g, b, a| {
                if a == 0 {
                    return [r, g, b, a];
                }
                let adj = |ch: u8| -> u8 {
                    let v = (f32::from(ch) / 255.0 + bright_off - 0.5) * c_factor + 0.5;
                    (v.clamp(0.0, 1.0) * 255.0).round() as u8
                };
                [adj(r), adj(g), adj(b), a]
            });
        }
        FilterOp::InvertColors => {
            apply_per_pixel(&mut dst, src, bounds, selection, |r, g, b, a| {
                if a == 0 {
                    [r, g, b, a]
                } else {
                    [255 - r, 255 - g, 255 - b, a]
                }
            });
        }
        FilterOp::GaussianBlur { radius } => {
            let blurred = gaussian_blur_buffer(src, radius, bounds);
            blend_filtered_region(&mut dst, src, &blurred, bounds, alpha_lock, selection);
        }
        FilterOp::AutoOutline {
            width,
            color,
            pixelated,
            position,
        } => {
            if width == 0 || (alpha_lock && position == OutlinePosition::Outside) {
                return (dst, None);
            }
            let outlined =
                auto_outline_buffer(src, width.clamp(1, 24), color, pixelated, position, bounds);
            blend_filtered_region(&mut dst, src, &outlined, bounds, alpha_lock, selection);
        }
    }

    let dirty = compute_diff_bounds(src, &dst, bounds, w, h);
    (dst, dirty)
}

fn apply_per_pixel<F>(
    dst: &mut CanvasBuffer,
    src: &CanvasBuffer,
    bounds: DirtyRect,
    selection: Option<&SelectionMask>,
    f: F,
) where
    F: Fn(u8, u8, u8, u8) -> [u8; 4],
{
    let w = src.width() as usize;
    let src_bytes = src.as_bytes();
    let dst_bytes = dst.as_bytes_mut();
    for y in bounds.y..(bounds.y + bounds.height) {
        for x in bounds.x..(bounds.x + bounds.width) {
            let sel_a = selection.map_or(1.0, |s| f32::from(s.alpha_at(x, y)) / 255.0);
            if sel_a <= 0.0 {
                continue;
            }
            let idx = (y as usize * w + x as usize) * 4;
            let mapped = f(
                src_bytes[idx],
                src_bytes[idx + 1],
                src_bytes[idx + 2],
                src_bytes[idx + 3],
            );
            if sel_a >= 0.999 {
                dst_bytes[idx..idx + 4].copy_from_slice(&mapped);
            } else {
                for c in 0..4 {
                    let v = f32::from(src_bytes[idx + c]) * (1.0 - sel_a)
                        + f32::from(mapped[c]) * sel_a;
                    dst_bytes[idx + c] = v.round().clamp(0.0, 255.0) as u8;
                }
            }
        }
    }
}

fn blend_filtered_region(
    dst: &mut CanvasBuffer,
    src: &CanvasBuffer,
    filtered: &CanvasBuffer,
    bounds: DirtyRect,
    alpha_lock: bool,
    selection: Option<&SelectionMask>,
) {
    let w = src.width() as usize;
    let s = src.as_bytes();
    let f = filtered.as_bytes();
    let d = dst.as_bytes_mut();
    for y in bounds.y..(bounds.y + bounds.height) {
        for x in bounds.x..(bounds.x + bounds.width) {
            let sel_a = selection.map_or(1.0, |m| f32::from(m.alpha_at(x, y)) / 255.0);
            if sel_a <= 0.0 {
                continue;
            }
            let idx = (y as usize * w + x as usize) * 4;
            let orig_a = s[idx + 3];
            if alpha_lock && orig_a == 0 {
                continue;
            }
            for c in 0..4 {
                let v = f32::from(s[idx + c]) * (1.0 - sel_a) + f32::from(f[idx + c]) * sel_a;
                d[idx + c] = v.round().clamp(0.0, 255.0) as u8;
            }
            if alpha_lock {
                d[idx + 3] = orig_a;
            }
        }
    }
}

fn compute_diff_bounds(
    src: &CanvasBuffer,
    dst: &CanvasBuffer,
    bounds: DirtyRect,
    w: u32,
    h: u32,
) -> Option<DirtyRect> {
    let mut min_x = i32::MAX;
    let mut max_x = i32::MIN;
    let mut min_y = i32::MAX;
    let mut max_y = i32::MIN;
    let sb = src.as_bytes();
    let db = dst.as_bytes();
    for y in bounds.y..(bounds.y + bounds.height) {
        for x in bounds.x..(bounds.x + bounds.width) {
            let idx = (y as usize * w as usize + x as usize) * 4;
            if sb[idx..idx + 4] != db[idx..idx + 4] {
                min_x = min_x.min(x as i32);
                max_x = max_x.max(x as i32);
                min_y = min_y.min(y as i32);
                max_y = max_y.max(y as i32);
            }
        }
    }
    (min_x <= max_x && min_y <= max_y)
        .then(|| DirtyRect::from_inclusive_bounds(min_x, min_y, max_x, max_y, w, h))
        .flatten()
}

fn gaussian_blur_buffer(src: &CanvasBuffer, radius: f32, bounds: DirtyRect) -> CanvasBuffer {
    let w = src.width() as usize;
    let h = src.height() as usize;
    let r = radius.clamp(0.5, 24.0);
    let k_rad = r.ceil() as i32;
    let sigma = (r * 0.5).max(0.45);
    let two_sigma2 = 2.0 * sigma * sigma;
    let mut weights = Vec::with_capacity((k_rad * 2 + 1) as usize);
    let mut weight_sum = 0.0f32;
    for d in -k_rad..=k_rad {
        let wt = (-((d * d) as f32) / two_sigma2).exp();
        weights.push(wt);
        weight_sum += wt;
    }
    for wt in &mut weights {
        *wt /= weight_sum;
    }

    let x0 = bounds.x.saturating_sub(k_rad as u32) as usize;
    let y0 = bounds.y.saturating_sub(k_rad as u32) as usize;
    let x1 = ((bounds.x + bounds.width + k_rad as u32) as usize).min(w);
    let y1 = ((bounds.y + bounds.height + k_rad as u32) as usize).min(h);

    // Premultiply only in the working bounding region
    let mut temp = vec![0.0f32; w * h * 4];
    let sb = src.as_bytes();
    for y in y0..y1 {
        for x in bounds.x as usize..(bounds.x + bounds.width) as usize {
            let mut pr = 0.0f32;
            let mut pg = 0.0f32;
            let mut pb = 0.0f32;
            let mut pa = 0.0f32;
            for (ki, dx) in (-k_rad..=k_rad).enumerate() {
                let sx = (x as i32 + dx).clamp(0, w as i32 - 1) as usize;
                let s_idx = (y * w + sx) * 4;
                let sa = f32::from(sb[s_idx + 3]) / 255.0;
                let wt = weights[ki];
                pr += f32::from(sb[s_idx]) * sa * wt;
                pg += f32::from(sb[s_idx + 1]) * sa * wt;
                pb += f32::from(sb[s_idx + 2]) * sa * wt;
                pa += sa * wt;
            }
            let t_idx = (y * w + x) * 4;
            temp[t_idx] = pr;
            temp[t_idx + 1] = pg;
            temp[t_idx + 2] = pb;
            temp[t_idx + 3] = pa;
        }
    }

    let mut out = src.clone();
    let ob = out.as_bytes_mut();
    let _ = (x0, x1);
    for y in bounds.y as usize..(bounds.y + bounds.height) as usize {
        for x in bounds.x as usize..(bounds.x + bounds.width) as usize {
            let mut pr = 0.0f32;
            let mut pg = 0.0f32;
            let mut pb = 0.0f32;
            let mut pa = 0.0f32;
            for (ki, dy) in (-k_rad..=k_rad).enumerate() {
                let sy = (y as i32 + dy).clamp(0, h as i32 - 1) as usize;
                let t_idx = (sy * w + x) * 4;
                let wt = weights[ki];
                pr += temp[t_idx] * wt;
                pg += temp[t_idx + 1] * wt;
                pb += temp[t_idx + 2] * wt;
                pa += temp[t_idx + 3] * wt;
            }
            let d_idx = (y * w + x) * 4;
            if pa <= 1e-4 {
                ob[d_idx..d_idx + 4].fill(0);
            } else {
                let inv_a = 1.0 / pa;
                ob[d_idx] = (pr * inv_a).round().clamp(0.0, 255.0) as u8;
                ob[d_idx + 1] = (pg * inv_a).round().clamp(0.0, 255.0) as u8;
                ob[d_idx + 2] = (pb * inv_a).round().clamp(0.0, 255.0) as u8;
                ob[d_idx + 3] = (pa * 255.0).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    out
}

/// Precomputed exact Euclidean distance transform cache for fast interactive [`FilterOp::AutoOutline`] previews.
#[derive(Debug, Clone)]
pub struct OutlineCache {
    pub bounds: DirtyRect,
    pub dist_to_opaque: Vec<f32>,
    pub dist_to_transparent: Vec<f32>,
}

impl OutlineCache {
    /// Builds an exact `O(W·H)` 2-pass Felzenszwalb Euclidean distance transform over the ink bounding box.
    #[must_use]
    pub fn build(src: &CanvasBuffer, pad: u32) -> Self {
        let w = src.width();
        let h = src.height();
        let bounds = match src.content_bounds() {
            Some(cb) => {
                let x0 = cb.x.saturating_sub(pad);
                let y0 = cb.y.saturating_sub(pad);
                let x1 = (cb.x + cb.width + pad).min(w);
                let y1 = (cb.y + cb.height + pad).min(h);
                DirtyRect {
                    x: x0,
                    y: y0,
                    width: x1.saturating_sub(x0).max(1),
                    height: y1.saturating_sub(y0).max(1),
                }
            }
            None => DirtyRect {
                x: 0,
                y: 0,
                width: 1.min(w),
                height: 1.min(h),
            },
        };
        let rw = bounds.width as usize;
        let rh = bounds.height as usize;
        let n = rw * rh;
        let sb = src.as_bytes();
        let cw = w as usize;
        const INF: f32 = 1e12;

        let mut grid_op = vec![INF; n];
        let mut grid_tr = vec![INF; n];
        for row in 0..rh {
            let sy = (bounds.y as usize + row) * cw;
            for col in 0..rw {
                let sx = bounds.x as usize + col;
                let a = sb[(sy + sx) * 4 + 3];
                let idx = row * rw + col;
                if a >= 32 {
                    grid_op[idx] = 0.0;
                } else {
                    grid_tr[idx] = 0.0;
                }
            }
        }
        // Treat canvas border outside bounds when bounds touch canvas edge as transparent boundary for Inside outlines
        let dist_to_opaque = edt_2d(grid_op, rw, rh);
        let dist_to_transparent = edt_2d(grid_tr, rw, rh);
        Self {
            bounds,
            dist_to_opaque,
            dist_to_transparent,
        }
    }

    /// Renders an outline in one linear `O(W·H)` pass using the precomputed distance fields.
    #[must_use]
    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &self,
        src: &CanvasBuffer,
        width: u32,
        color: Rgba,
        pixelated: bool,
        position: OutlinePosition,
        alpha_lock: bool,
        selection: Option<&SelectionMask>,
    ) -> CanvasBuffer {
        let mut out = src.clone();
        if width == 0 || (alpha_lock && position == OutlinePosition::Outside) {
            return out;
        }
        let w = src.width() as usize;
        let sb = src.as_bytes();
        let rw = self.bounds.width as usize;
        let rh = self.bounds.height as usize;

        let (ext_r, int_r) = match position {
            OutlinePosition::Outside => (width as f32, 0.0),
            OutlinePosition::Inside => (0.0, width as f32),
            OutlinePosition::Center => (width as f32 * 0.5, width as f32 * 0.5),
        };

        for row in 0..rh {
            let y = self.bounds.y + row as u32;
            for col in 0..rw {
                let x = self.bounds.x + col as u32;
                let sel_a = selection.map_or(1.0, |m| f32::from(m.alpha_at(x, y)) / 255.0);
                if sel_a <= 0.0 {
                    continue;
                }
                let ci = row * rw + col;
                let idx = (y as usize * w + x as usize) * 4;
                let orig_a = sb[idx + 3];
                if alpha_lock && orig_a == 0 {
                    continue;
                }

                let (cov, draw_over) = match position {
                    OutlinePosition::Outside => {
                        if orig_a >= 250 {
                            continue;
                        }
                        let dist = self.dist_to_opaque[ci];
                        if dist > ext_r + 1.0 {
                            continue;
                        }
                        let c = if pixelated {
                            if dist <= ext_r + 0.15 { 1.0 } else { 0.0 }
                        } else {
                            (ext_r + 0.5 - dist).clamp(0.0, 1.0)
                        };
                        (c, false)
                    }
                    OutlinePosition::Inside => {
                        if orig_a < 32 {
                            continue;
                        }
                        let dist = self.dist_to_transparent[ci];
                        if dist > int_r + 1.0 {
                            continue;
                        }
                        let c = if pixelated {
                            if dist <= int_r + 0.15 { 1.0 } else { 0.0 }
                        } else {
                            (int_r + 0.5 - dist).clamp(0.0, 1.0)
                        };
                        (c, true)
                    }
                    OutlinePosition::Center => {
                        let dist = if orig_a >= 32 {
                            self.dist_to_transparent[ci]
                        } else {
                            self.dist_to_opaque[ci]
                        };
                        let limit = ext_r.max(0.5);
                        if dist > limit + 1.0 {
                            continue;
                        }
                        let c = if pixelated {
                            if dist <= limit + 0.15 { 1.0 } else { 0.0 }
                        } else {
                            (limit + 0.5 - dist).clamp(0.0, 1.0)
                        };
                        (c, orig_a >= 32)
                    }
                };

                if cov <= 0.01 {
                    continue;
                }
                let raw_a = if pixelated {
                    f32::from(color.a) * sel_a
                } else {
                    f32::from(color.a) * cov * sel_a
                };
                let stroke_a = raw_a.round().clamp(0.0, 255.0) as u8;
                if stroke_a == 0 {
                    continue;
                }
                let mut result = Rgba::new(color.r, color.g, color.b, stroke_a);
                if orig_a > 0 {
                    let fg_a = if draw_over {
                        f32::from(stroke_a) / 255.0
                    } else {
                        f32::from(orig_a) / 255.0
                    };
                    let bg_a = if draw_over {
                        f32::from(orig_a) / 255.0
                    } else {
                        f32::from(stroke_a) / 255.0
                    };
                    let (fg_rgb, bg_rgb) = if draw_over {
                        (
                            [color.r, color.g, color.b],
                            [sb[idx], sb[idx + 1], sb[idx + 2]],
                        )
                    } else {
                        (
                            [sb[idx], sb[idx + 1], sb[idx + 2]],
                            [color.r, color.g, color.b],
                        )
                    };
                    let out_a = if draw_over && position == OutlinePosition::Inside || alpha_lock {
                        f32::from(orig_a) / 255.0
                    } else {
                        fg_a + bg_a * (1.0 - fg_a)
                    };
                    if out_a > 0.0 {
                        let inv = 1.0 / (fg_a + bg_a * (1.0 - fg_a)).max(1e-4);
                        let mix = |fc: u8, bc: u8| -> u8 {
                            ((fg_a * f32::from(fc) + bg_a * (1.0 - fg_a) * f32::from(bc)) * inv)
                                .round()
                                .clamp(0.0, 255.0) as u8
                        };
                        result = Rgba::new(
                            mix(fg_rgb[0], bg_rgb[0]),
                            mix(fg_rgb[1], bg_rgb[1]),
                            mix(fg_rgb[2], bg_rgb[2]),
                            (out_a * 255.0).round().clamp(0.0, 255.0) as u8,
                        );
                    }
                }
                out.set_pixel_unchecked(x, y, result);
            }
        }
        out
    }
}

fn edt_1d(f: &[f32], d: &mut [f32], v: &mut [usize], z: &mut [f32]) {
    let n = f.len();
    if n == 0 {
        return;
    }
    let mut k = 0usize;
    v[0] = 0;
    z[0] = f32::NEG_INFINITY;
    z[1] = f32::INFINITY;
    for q in 1..n {
        let fq = f[q];
        loop {
            let vk = v[k];
            let s = ((fq + (q * q) as f32) - (f[vk] + (vk * vk) as f32)) / (2 * (q - vk)) as f32;
            if s <= z[k] {
                if k == 0 {
                    v[0] = q;
                    z[0] = f32::NEG_INFINITY;
                    z[1] = f32::INFINITY;
                    break;
                }
                k -= 1;
            } else {
                k += 1;
                v[k] = q;
                z[k] = s;
                z[k + 1] = f32::INFINITY;
                break;
            }
        }
    }
    let mut k = 0usize;
    for (q, slot) in d.iter_mut().enumerate().take(n) {
        while z[k + 1] < q as f32 {
            k += 1;
        }
        let dx = q as f32 - v[k] as f32;
        *slot = dx * dx + f[v[k]];
    }
}

fn edt_2d(mut grid: Vec<f32>, w: usize, h: usize) -> Vec<f32> {
    if w == 0 || h == 0 {
        return Vec::new();
    }
    let max_dim = w.max(h);
    let mut col_f = vec![0.0f32; h];
    let mut col_d = vec![0.0f32; h];
    let mut v = vec![0usize; max_dim];
    let mut z = vec![0.0f32; max_dim + 1];

    // Pass 1: columns
    for x in 0..w {
        for y in 0..h {
            col_f[y] = grid[y * w + x];
        }
        edt_1d(&col_f, &mut col_d, &mut v[..h], &mut z[..=h]);
        for y in 0..h {
            grid[y * w + x] = col_d[y];
        }
    }

    // Pass 2: rows
    let mut row_d = vec![0.0f32; w];
    for y in 0..h {
        let row_slice = &grid[y * w..(y + 1) * w];
        edt_1d(row_slice, &mut row_d, &mut v[..w], &mut z[..=w]);
        for x in 0..w {
            grid[y * w + x] = row_d[x].sqrt();
        }
    }
    grid
}

fn auto_outline_buffer(
    src: &CanvasBuffer,
    width: u32,
    color: Rgba,
    pixelated: bool,
    position: OutlinePosition,
    bounds: DirtyRect,
) -> CanvasBuffer {
    let cache = OutlineCache::build(src, width.clamp(1, 24) + 2);
    let res = cache.render(src, width, color, pixelated, position, false, None);
    let mut out = src.clone();
    out.copy_region_from(&res, bounds);
    out
}

fn rgb_to_hsl(r: u8, g: u8, b: u8) -> (f32, f32, f32) {
    let rf = f32::from(r) / 255.0;
    let gf = f32::from(g) / 255.0;
    let bf = f32::from(b) / 255.0;
    let max = rf.max(gf).max(bf);
    let min = rf.min(gf).min(bf);
    let l = (max + min) * 0.5;
    if (max - min).abs() < 1e-6 {
        return (0.0, 0.0, l);
    }
    let d = max - min;
    let s = if l > 0.5 {
        d / (2.0 - max - min)
    } else {
        d / (max + min)
    };
    let mut h = if (max - rf).abs() < 1e-6 {
        (gf - bf) / d + if gf < bf { 6.0 } else { 0.0 }
    } else if (max - gf).abs() < 1e-6 {
        (bf - rf) / d + 2.0
    } else {
        (rf - gf) / d + 4.0
    };
    h /= 6.0;
    (h, s, l)
}

fn hsl_to_rgb(h: f32, s: f32, l: f32) -> (u8, u8, u8) {
    if s <= 1e-5 {
        let v = (l * 255.0).round().clamp(0.0, 255.0) as u8;
        return (v, v, v);
    }
    let hue2rgb = |p: f32, q: f32, mut t: f32| -> f32 {
        if t < 0.0 {
            t += 1.0;
        }
        if t > 1.0 {
            t -= 1.0;
        }
        if t < 1.0 / 6.0 {
            return p + (q - p) * 6.0 * t;
        }
        if t < 0.5 {
            return q;
        }
        if t < 2.0 / 3.0 {
            return p + (q - p) * (2.0 / 3.0 - t) * 6.0;
        }
        p
    };
    let q = if l < 0.5 {
        l * (1.0 + s)
    } else {
        l + s - l * s
    };
    let p = 2.0 * l - q;
    let r = (hue2rgb(p, q, h + 1.0 / 3.0) * 255.0)
        .round()
        .clamp(0.0, 255.0) as u8;
    let g = (hue2rgb(p, q, h) * 255.0).round().clamp(0.0, 255.0) as u8;
    let b = (hue2rgb(p, q, h - 1.0 / 3.0) * 255.0)
        .round()
        .clamp(0.0, 255.0) as u8;
    (r, g, b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas::Rgba;

    #[test]
    fn filters_invert_blur_hsl_and_outline_work() {
        let mut buf = CanvasBuffer::new(24, 24);
        for y in 8..16 {
            for x in 8..16 {
                buf.set_pixel_unchecked(x, y, Rgba::new(200, 40, 40, 255));
            }
        }

        let (inv, dirty) = apply_filter_to_buffer(&buf, FilterOp::InvertColors, false, None);
        assert!(dirty.is_some());
        assert_eq!(inv.pixel(12, 12), Some(Rgba::new(55, 215, 215, 255)));
        assert_eq!(inv.pixel(0, 0), Some(Rgba::TRANSPARENT));

        let (outl, _) = apply_filter_to_buffer(
            &buf,
            FilterOp::AutoOutline {
                width: 2,
                color: Rgba::new(255, 255, 0, 255),
                pixelated: true,
                position: OutlinePosition::Outside,
            },
            false,
            None,
        );
        assert_eq!(outl.pixel(7, 12), Some(Rgba::new(255, 255, 0, 255)));
        assert_eq!(outl.pixel(12, 12), Some(Rgba::new(200, 40, 40, 255)));

        let (in_outl, _) = apply_filter_to_buffer(
            &buf,
            FilterOp::AutoOutline {
                width: 1,
                color: Rgba::new(0, 255, 0, 255),
                pixelated: true,
                position: OutlinePosition::Inside,
            },
            false,
            None,
        );
        assert_eq!(in_outl.pixel(8, 12), Some(Rgba::new(0, 255, 0, 255)));
        assert_eq!(in_outl.pixel(12, 12), Some(Rgba::new(200, 40, 40, 255)));

        let (blurred, _) =
            apply_filter_to_buffer(&buf, FilterOp::GaussianBlur { radius: 2.0 }, false, None);
        assert!(blurred.pixel(7, 12).unwrap().a > 0);
    }
}
