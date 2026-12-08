//! Right-click Krita-style Quick Pop-Up Palette and inline Text Tool popover.

use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Sense, Stroke, Vec2};
use lelesketch_core::{BrushPreset, Rgba, TextKey, TextStamp};

use crate::theme::{
    ACCENT_BLUE, BG_PANEL, BG_PANEL_DARK, BORDER_SUBTLE, TEXT_MUTED, TEXT_PRIMARY, scrub_bar,
};
use crate::{ActiveTool, LelesketchApp};

impl LelesketchApp {
    /// Renders the right-click Quick Pop-Up Palette over the canvas when open.
    pub(crate) fn render_canvas_popup(&mut self, ctx: &egui::Context) {
        let Some(anchor) = self.quick_popup_pos else {
            return;
        };

        let screen = ctx.content_rect();
        let popup_w = 248.0;
        let clamped_x = anchor.x.clamp(
            screen.left() + 8.0,
            (screen.right() - popup_w - 8.0).max(8.0),
        );
        let clamped_y = anchor
            .y
            .clamp(screen.top() + 8.0, (screen.bottom() - 320.0).max(8.0));

        let mut close_requested = false;
        let area_resp = egui::Area::new(egui::Id::NULL.with("krita_quick_popup"))
            .order(egui::Order::Foreground)
            .fixed_pos(Pos2::new(clamped_x, clamped_y))
            .show(ctx, |ui| {
                egui::Frame::NONE
                    .fill(BG_PANEL)
                    .stroke(Stroke::new(1.0, ACCENT_BLUE))
                    .corner_radius(CornerRadius::same(3))
                    .inner_margin(egui::Margin::same(8))
                    .show(ui, |ui| {
                        ui.set_width(popup_w - 16.0);
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(self.t(TextKey::QuickPalette))
                                    .strong()
                                    .size(11.5)
                                    .color(TEXT_PRIMARY),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui.small_button("×").clicked() {
                                        close_requested = true;
                                    }
                                },
                            );
                        });
                        ui.separator();

                        // Custom Palette + FG/BG swatches
                        ui.horizontal_wrapped(|ui| {
                            let mut clicked_color: Option<Rgba> = None;
                            let mut palette_snapshot = Vec::with_capacity(self.palette.len() + 2);
                            palette_snapshot.push(self.fg_color);
                            if self.bg_color != self.fg_color {
                                palette_snapshot.push(self.bg_color);
                            }
                            for &c in &self.palette {
                                if !palette_snapshot.contains(&c) {
                                    palette_snapshot.push(c);
                                }
                            }
                            for c in palette_snapshot {
                                let col = Color32::from_rgba_unmultiplied(c.r, c.g, c.b, c.a);
                                let (r, resp) =
                                    ui.allocate_exact_size(Vec2::splat(19.0), Sense::click());
                                ui.painter().rect(
                                    r,
                                    2.0,
                                    col,
                                    Stroke::new(
                                        1.0,
                                        if c == self.fg_color {
                                            ACCENT_BLUE
                                        } else {
                                            BORDER_SUBTLE
                                        },
                                    ),
                                    egui::StrokeKind::Inside,
                                );
                                if resp.clicked() {
                                    clicked_color = Some(c);
                                }
                            }

                            let (add_r, add_resp) =
                                ui.allocate_exact_size(Vec2::splat(19.0), Sense::click());
                            ui.painter().rect(
                                add_r,
                                2.0,
                                BG_PANEL_DARK,
                                Stroke::new(1.0, BORDER_SUBTLE),
                                egui::StrokeKind::Inside,
                            );
                            ui.painter().text(
                                add_r.center(),
                                egui::Align2::CENTER_CENTER,
                                "+",
                                egui::FontId::proportional(13.0),
                                TEXT_PRIMARY,
                            );
                            if add_resp.on_hover_text(self.t(TextKey::AddSwatch)).clicked() {
                                self.add_current_color_to_palette();
                            }

                            if let Some(c) = clicked_color {
                                self.set_fg_color(c);
                                if self.tool == ActiveTool::Eraser {
                                    self.select_tool(ActiveTool::Brush);
                                }
                                close_requested = true;
                            }
                        });

                        ui.add_space(4.0);
                        // Brush scrubbers right under the cursor
                        let w = ui.available_width();
                        let size_txt = format!("{:.0} px", self.brush.size);
                        scrub_bar(
                            ui,
                            Vec2::new(w, 20.0),
                            self.t(TextKey::BrushSize),
                            &size_txt,
                            &mut self.brush.size,
                            1.0..=96.0,
                        );
                        let mut op_pct = self.brush.opacity * 100.0;
                        let op_txt = format!("{:.0}%", op_pct);
                        if scrub_bar(
                            ui,
                            Vec2::new(w, 20.0),
                            self.t(TextKey::Opacity),
                            &op_txt,
                            &mut op_pct,
                            5.0..=100.0,
                        ) {
                            self.brush.opacity = (op_pct / 100.0).clamp(0.05, 1.0);
                        }
                        let mut stab_pct = self.brush.smoothing * 100.0;
                        let stab_txt = format!("{:.0}%", stab_pct);
                        if scrub_bar(
                            ui,
                            Vec2::new(w, 20.0),
                            self.t(TextKey::Stabilizer),
                            &stab_txt,
                            &mut stab_pct,
                            0.0..=90.0,
                        ) {
                            self.brush.smoothing = (stab_pct / 100.0).clamp(0.0, 0.9);
                        }

                        ui.add_space(4.0);
                        // Quick brush presets
                        ui.horizontal_wrapped(|ui| {
                            let presets = [
                                (BrushPreset::Pencil, TextKey::PresetPencil),
                                (BrushPreset::InkPen, TextKey::PresetInk),
                                (BrushPreset::SoftAirbrush, TextKey::PresetSoft),
                                (BrushPreset::Marker, TextKey::PresetMarker),
                            ];
                            for (preset, key) in presets {
                                let selected = self.active_preset == Some(preset)
                                    && self.tool == ActiveTool::Brush;
                                if ui.selectable_label(selected, self.t(key)).clicked() {
                                    preset.apply(&mut self.brush);
                                    self.brush.color = self.fg_color;
                                    self.active_preset = Some(preset);
                                    self.select_tool(ActiveTool::Brush);
                                    close_requested = true;
                                }
                            }
                        });
                        ui.add_space(2.0);
                        let pix_label = self.t(TextKey::Pixelated);
                        let pix_tip = self.t(TextKey::PixelatedTooltip);
                        ui.toggle_value(&mut self.brush.pixelated, pix_label)
                            .on_hover_text(pix_tip);

                        ui.separator();
                        // Quick Symmetry & Canvas actions
                        ui.horizontal_wrapped(|ui| {
                            if ui
                                .selectable_label(
                                    self.project.symmetry.mirror_x,
                                    self.t(TextKey::MirrorX),
                                )
                                .clicked()
                            {
                                self.project.symmetry.mirror_x = !self.project.symmetry.mirror_x;
                            }
                            if ui
                                .selectable_label(
                                    self.project.symmetry.mirror_y,
                                    self.t(TextKey::MirrorY),
                                )
                                .clicked()
                            {
                                self.project.symmetry.mirror_y = !self.project.symmetry.mirror_y;
                            }
                            if ui.button(self.t(TextKey::FlipHorizontal)).clicked()
                                && let Some(delta) = self.project.flip_active_cel(true)
                            {
                                self.push_history(delta);
                                self.invalidate_full_canvas();
                                close_requested = true;
                            }
                            if ui.button(self.t(TextKey::FlipVertical)).clicked()
                                && let Some(delta) = self.project.flip_active_cel(false)
                            {
                                self.push_history(delta);
                                self.invalidate_full_canvas();
                                close_requested = true;
                            }
                        });

                        ui.horizontal_wrapped(|ui| {
                            if ui.button(self.t(TextKey::Copy)).clicked() {
                                self.copy_selection();
                                close_requested = true;
                            }
                            if ui.button(self.t(TextKey::Cut)).clicked() {
                                self.cut_selection();
                                close_requested = true;
                            }
                            if ui
                                .add_enabled(
                                    self.clipboard.is_some(),
                                    egui::Button::new(self.t(TextKey::Paste)),
                                )
                                .clicked()
                            {
                                self.paste_clipboard();
                                close_requested = true;
                            }
                            if self.selection.is_some()
                                && ui.button(self.t(TextKey::Deselect)).clicked()
                            {
                                self.clear_selection();
                                close_requested = true;
                            }
                        });
                    });
            });

        let clicked_outside = ctx.input(|i| {
            i.pointer.primary_pressed()
                && i.pointer
                    .interact_pos()
                    .is_some_and(|p| !area_resp.response.rect.contains(p))
        });
        if close_requested || clicked_outside || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.quick_popup_pos = None;
        }
    }

    /// Renders an inline floating editor when placing text with the Text tool (`T`).
    pub(crate) fn render_text_popover(
        &mut self,
        ctx: &egui::Context,
        canvas_rect: Rect,
        scale: f32,
    ) {
        let Some(canvas_pos) = self.text_anchor else {
            return;
        };
        let screen_pos = Pos2::new(
            canvas_rect.min.x + canvas_pos.x * scale,
            canvas_rect.min.y + canvas_pos.y * scale,
        );
        let mut apply_text = false;
        let mut cancel_text = false;

        egui::Area::new(egui::Id::NULL.with("text_tool_popover"))
            .order(egui::Order::Foreground)
            .fixed_pos(screen_pos + Vec2::new(0.0, 6.0))
            .show(ctx, |ui| {
                egui::Frame::NONE
                    .fill(BG_PANEL)
                    .stroke(Stroke::new(1.0, ACCENT_BLUE))
                    .corner_radius(CornerRadius::same(3))
                    .inner_margin(egui::Margin::same(8))
                    .show(ui, |ui| {
                        ui.set_width(240.0);
                        ui.label(
                            egui::RichText::new(self.t(TextKey::TextInputLabel))
                                .size(11.5)
                                .color(TEXT_MUTED),
                        );
                        let resp = ui.add(
                            egui::TextEdit::multiline(&mut self.text_draft)
                                .desired_rows(2)
                                .desired_width(224.0),
                        );
                        resp.request_focus();

                        let font_txt = format!("{:.0} px", self.text_font_size);
                        scrub_bar(
                            ui,
                            Vec2::new(224.0, 20.0),
                            self.t(TextKey::FontSize),
                            &font_txt,
                            &mut self.text_font_size,
                            10.0..=160.0,
                        );

                        ui.horizontal(|ui| {
                            if ui.button(self.t(TextKey::Apply)).clicked() {
                                apply_text = true;
                            }
                            if ui.button(self.t(TextKey::Cancel)).clicked() {
                                cancel_text = true;
                            }
                        });
                    });
            });

        if cancel_text || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.text_anchor = None;
            self.text_draft.clear();
        } else if apply_text {
            let stamp = TextStamp {
                font_bytes: &self.font_bytes,
                text: &self.text_draft,
                origin_x: canvas_pos.x,
                origin_y: canvas_pos.y,
                font_size: self.text_font_size,
                color: self.fg_color,
            };
            if let Some(delta) = self
                .project
                .stamp_text_active_cel(&stamp, self.selection.as_ref())
            {
                self.record_dirty(Some(delta.rect));
                self.push_history(delta);
            }
            self.text_anchor = None;
            self.text_draft.clear();
        }

        // Keep dark background visible in popup theme
        let _ = BG_PANEL_DARK;
    }
}
