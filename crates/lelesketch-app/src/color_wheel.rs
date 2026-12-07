//! Interactive HSV Color Wheel widget inspired by Krita's Advanced Color Selector.

use std::f32::consts::TAU;

use eframe::egui::{self, Color32, Mesh, Pos2, Rect, Stroke, Vec2, ecolor::Hsva, epaint::Vertex};
use lelesketch_core::Rgba;

/// Persistent HSV state so Hue/Saturation don't collapse when Value or Saturation hits zero.
#[derive(Debug, Clone, Copy)]
pub struct ColorWheelState {
    pub hue: f32,
    pub sat: f32,
    pub val: f32,
    dragging_ring: bool,
    dragging_box: bool,
}

impl Default for ColorWheelState {
    fn default() -> Self {
        Self {
            hue: 0.0,
            sat: 0.0,
            val: 0.11,
            dragging_ring: false,
            dragging_box: false,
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

    /// Renders the hue ring + inner SV square and updates `color` on interaction.
    pub fn ui(&mut self, ui: &mut egui::Ui, color: &mut Rgba, diameter: f32) -> bool {
        let (rect, response) =
            ui.allocate_exact_size(Vec2::splat(diameter), egui::Sense::click_and_drag());
        let center = rect.center();
        let outer_r = diameter * 0.48;
        let inner_r = outer_r * 0.76;
        let half_box = inner_r * 0.68;
        let sv_rect = Rect::from_center_size(center, Vec2::splat(half_box * 2.0));

        if (response.drag_started() || response.clicked())
            && let Some(pos) = response.interact_pointer_pos()
        {
            let dist = pos.distance(center);
            if dist >= inner_r * 0.92 && dist <= outer_r * 1.08 {
                self.dragging_ring = true;
                self.dragging_box = false;
            } else if sv_rect.expand(4.0).contains(pos) {
                self.dragging_box = true;
                self.dragging_ring = false;
            }
        }
        if !ui.input(|i| i.pointer.primary_down()) {
            self.dragging_ring = false;
            self.dragging_box = false;
        }

        let mut changed = false;
        if (self.dragging_ring || self.dragging_box)
            && let Some(pos) = ui.input(|i| i.pointer.interact_pos())
        {
            if self.dragging_ring {
                let delta = pos - center;
                let angle = delta.y.atan2(delta.x).rem_euclid(TAU);
                self.hue = angle / TAU;
                changed = true;
            } else if self.dragging_box {
                self.sat = ((pos.x - sv_rect.left()) / sv_rect.width()).clamp(0.0, 1.0);
                self.val = (1.0 - (pos.y - sv_rect.top()) / sv_rect.height()).clamp(0.0, 1.0);
                changed = true;
            }
        }

        if changed {
            *color = self.to_rgba(color.a);
        }

        let painter = ui.painter();
        paint_hue_ring(painter, center, inner_r, outer_r);
        paint_sv_square(painter, sv_rect, self.hue);

        // Hue indicator on ring
        let hue_angle = self.hue * TAU;
        let mid_r = (inner_r + outer_r) * 0.5;
        let hue_pos = center + Vec2::new(hue_angle.cos() * mid_r, hue_angle.sin() * mid_r);
        painter.circle_stroke(
            hue_pos,
            (outer_r - inner_r) * 0.36,
            Stroke::new(1.8, Color32::WHITE),
        );
        painter.circle_stroke(
            hue_pos,
            (outer_r - inner_r) * 0.36 + 1.0,
            Stroke::new(1.0, Color32::BLACK),
        );

        // SV selector indicator inside square
        let sv_pos = Pos2::new(
            sv_rect.left() + self.sat * sv_rect.width(),
            sv_rect.bottom() - self.val * sv_rect.height(),
        );
        painter.circle_stroke(sv_pos, 4.5, Stroke::new(1.6, Color32::WHITE));
        painter.circle_stroke(sv_pos, 5.5, Stroke::new(1.0, Color32::BLACK));

        changed
    }
}

fn paint_hue_ring(painter: &egui::Painter, center: Pos2, inner_r: f32, outer_r: f32) {
    const SEGMENTS: usize = 72;
    let mut mesh = Mesh::default();
    for i in 0..=SEGMENTS {
        let t = (i as f32) / (SEGMENTS as f32);
        let angle = t * TAU;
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
}

fn paint_sv_square(painter: &egui::Painter, rect: Rect, hue: f32) {
    let pure_hue = Color32::from(Hsva::new(hue, 1.0, 1.0, 1.0));
    let mesh = Mesh {
        vertices: vec![
            Vertex::untextured(rect.left_top(), Color32::WHITE),
            Vertex::untextured(rect.right_top(), pure_hue),
            Vertex::untextured(rect.right_bottom(), Color32::BLACK),
            Vertex::untextured(rect.left_bottom(), Color32::BLACK),
        ],
        indices: vec![0, 1, 2, 0, 2, 3],
        ..Default::default()
    };
    painter.add(mesh);
    painter.rect_stroke(
        rect,
        0.0,
        Stroke::new(1.0, Color32::from_rgb(20, 22, 26)),
        egui::StrokeKind::Outside,
    );
}
