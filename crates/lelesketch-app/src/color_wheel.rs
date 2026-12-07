//! Interactive HSV Color Wheel with rotating SV Triangle inspired by Krita.

use std::f32::consts::TAU;

use eframe::egui::{self, Color32, Mesh, Pos2, Stroke, Vec2, ecolor::Hsva, epaint::Vertex};
use lelesketch_core::Rgba;

/// Persistent HSV state so Hue/Saturation don't collapse when Value or Saturation hits zero.
#[derive(Debug, Clone, Copy)]
pub struct ColorWheelState {
    pub hue: f32,
    pub sat: f32,
    pub val: f32,
    dragging_ring: bool,
    dragging_triangle: bool,
}

impl Default for ColorWheelState {
    fn default() -> Self {
        Self {
            hue: 0.68,
            sat: 0.55,
            val: 0.80,
            dragging_ring: false,
            dragging_triangle: false,
        }
    }
}

impl ColorWheelState {
    pub fn set_from_rgba(&mut self, rgba: Rgba) {
        let hsva = Hsva::from_srgba_unmultiplied([rgba.r, rgba.g, rgba.b, rgba.a]);
        if hsva.s > 0.001 {
            self.hue = hsva.h;
        }
        self.sat = hsva.s;
        self.val = hsva.v;
    }

    #[must_use]
    pub fn to_rgba(self, alpha: u8) -> Rgba {
        let [r, g, b, _] = Hsva::new(self.hue, self.sat, self.val, 1.0).to_srgba_unmultiplied();
        Rgba::new(r, g, b, alpha)
    }

    /// Renders the hue ring + rotating equilateral SV triangle and updates `color`.
    pub fn ui(&mut self, ui: &mut egui::Ui, color: &mut Rgba, diameter: f32) -> bool {
        let (rect, response) =
            ui.allocate_exact_size(Vec2::splat(diameter), egui::Sense::click_and_drag());
        let center = rect.center();
        let outer_r = diameter * 0.48;
        let inner_r = outer_r * 0.77;
        let tri_r = inner_r * 0.92;

        let hue_angle = self.hue * TAU - std::f32::consts::FRAC_PI_2;
        let v_hue = vertex_at(center, tri_r, hue_angle);
        let v_white = vertex_at(center, tri_r, hue_angle + TAU / 3.0);
        let v_black = vertex_at(center, tri_r, hue_angle + 2.0 * TAU / 3.0);

        if (response.drag_started() || response.clicked())
            && let Some(pos) = response.interact_pointer_pos()
        {
            let dist = pos.distance(center);
            if dist >= inner_r * 0.94 && dist <= outer_r * 1.08 {
                self.dragging_ring = true;
                self.dragging_triangle = false;
            } else if dist < inner_r * 0.94 {
                self.dragging_triangle = true;
                self.dragging_ring = false;
            }
        }
        if !ui.input(|i| i.pointer.primary_down()) {
            self.dragging_ring = false;
            self.dragging_triangle = false;
        }

        let mut changed = false;
        if (self.dragging_ring || self.dragging_triangle)
            && let Some(pos) = ui.input(|i| i.pointer.interact_pos())
        {
            if self.dragging_ring {
                let delta = pos - center;
                let angle = (delta.y.atan2(delta.x) + std::f32::consts::FRAC_PI_2).rem_euclid(TAU);
                self.hue = angle / TAU;
                changed = true;
            } else if self.dragging_triangle {
                let (w_hue, w_white, w_black) = barycentric_clamped(pos, v_hue, v_white, v_black);
                let val = (1.0 - w_black).clamp(0.0, 1.0);
                let sat = if val > 0.0005 {
                    (w_hue / val).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                self.val = val;
                self.sat = sat;
                let _ = w_white;
                changed = true;
            }
        }

        if changed {
            *color = self.to_rgba(color.a);
        }

        // Recompute vertices with updated hue so indicator stays locked on the same frame.
        let hue_angle = self.hue * TAU - std::f32::consts::FRAC_PI_2;
        let v_hue = vertex_at(center, tri_r, hue_angle);
        let v_white = vertex_at(center, tri_r, hue_angle + TAU / 3.0);
        let v_black = vertex_at(center, tri_r, hue_angle + 2.0 * TAU / 3.0);

        let painter = ui.painter();
        paint_hue_ring(painter, center, inner_r, outer_r);
        paint_sv_triangle(painter, v_hue, v_white, v_black, self.hue);

        // Hue indicator tick on ring
        let mid_r = (inner_r + outer_r) * 0.5;
        let hue_pos = vertex_at(center, mid_r, hue_angle);
        let ring_half = (outer_r - inner_r) * 0.34;
        painter.circle_stroke(hue_pos, ring_half, Stroke::new(1.8, Color32::WHITE));
        painter.circle_stroke(
            hue_pos,
            ring_half + 1.1,
            Stroke::new(1.0, Color32::from_rgb(16, 18, 22)),
        );

        // SV indicator inside triangle via barycentric weights
        let w_hue = self.sat * self.val;
        let w_white = (1.0 - self.sat) * self.val;
        let w_black = 1.0 - self.val;
        let sv_pos = Pos2::new(
            v_hue.x * w_hue + v_white.x * w_white + v_black.x * w_black,
            v_hue.y * w_hue + v_white.y * w_white + v_black.y * w_black,
        );
        painter.circle_stroke(sv_pos, 4.5, Stroke::new(1.6, Color32::WHITE));
        painter.circle_stroke(sv_pos, 5.6, Stroke::new(1.0, Color32::from_rgb(16, 18, 22)));

        changed
    }
}

fn vertex_at(center: Pos2, radius: f32, angle: f32) -> Pos2 {
    center + Vec2::new(angle.cos() * radius, angle.sin() * radius)
}

fn barycentric_clamped(p: Pos2, a: Pos2, b: Pos2, c: Pos2) -> (f32, f32, f32) {
    let v0 = b - a;
    let v1 = c - a;
    let v2 = p - a;
    let d00 = v0.dot(v0);
    let d01 = v0.dot(v1);
    let d11 = v1.dot(v1);
    let d20 = v2.dot(v0);
    let d21 = v2.dot(v1);
    let denom = d00 * d11 - d01 * d01;
    if denom.abs() < 1e-6 {
        return (1.0, 0.0, 0.0);
    }
    let mut wb = (d11 * d20 - d01 * d21) / denom;
    let mut wc = (d00 * d21 - d01 * d20) / denom;
    let mut wa = 1.0 - wb - wc;

    wa = wa.max(0.0);
    wb = wb.max(0.0);
    wc = wc.max(0.0);
    let sum = (wa + wb + wc).max(1e-6);
    (wa / sum, wb / sum, wc / sum)
}

fn paint_hue_ring(painter: &egui::Painter, center: Pos2, inner_r: f32, outer_r: f32) {
    const SEGMENTS: usize = 96;
    let mut mesh = Mesh::default();
    for i in 0..=SEGMENTS {
        let t = (i as f32) / (SEGMENTS as f32);
        let angle = t * TAU - std::f32::consts::FRAC_PI_2;
        let dir = Vec2::new(angle.cos(), angle.sin());
        let color = Color32::from(Hsva::new(t, 1.0, 1.0, 1.0));
        mesh.vertices
            .push(Vertex::untextured(center + dir * inner_r, color));
        mesh.vertices
            .push(Vertex::untextured(center + dir * outer_r, color));
    }
    for i in 0..SEGMENTS as u32 {
        let base = i * 2;
        mesh.indices.extend_from_slice(&[base, base + 1, base + 2]);
        mesh.indices
            .extend_from_slice(&[base + 1, base + 3, base + 2]);
    }
    painter.add(mesh);
    painter.circle_stroke(
        center,
        outer_r,
        Stroke::new(1.0, Color32::from_rgb(20, 22, 26)),
    );
    painter.circle_stroke(
        center,
        inner_r,
        Stroke::new(1.0, Color32::from_rgb(20, 22, 26)),
    );
}

fn paint_sv_triangle(painter: &egui::Painter, v_hue: Pos2, v_white: Pos2, v_black: Pos2, hue: f32) {
    let pure_hue = Color32::from(Hsva::new(hue, 1.0, 1.0, 1.0));
    let mesh = Mesh {
        vertices: vec![
            Vertex::untextured(v_hue, pure_hue),
            Vertex::untextured(v_white, Color32::WHITE),
            Vertex::untextured(v_black, Color32::BLACK),
        ],
        indices: vec![0, 1, 2],
        ..Default::default()
    };
    painter.add(mesh);
    painter.add(egui::Shape::closed_line(
        vec![v_hue, v_white, v_black],
        Stroke::new(1.0, Color32::from_rgb(20, 22, 26)),
    ));
}
