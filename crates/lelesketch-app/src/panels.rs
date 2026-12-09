//! Right dockers (Color Selector, Layer Tracks, Brush Presets) and multi-track Dope-Sheet Timeline.

use eframe::egui::{self, Color32, Pos2, Rect, Sense, Stroke, Vec2};
use lelesketch_core::{
    AudioTrack, BlendMode, BrushPreset, HistoryEntry, PEAKS_PER_SECOND, Rgba, TextKey,
};

use crate::icons::{IconKind, icon_button, paint_icon};
use crate::theme::{
    ACCENT_BLUE, ACCENT_ROW, BG_PANEL, BG_PANEL_DARK, BG_WIDGET, BG_WIDGET_HOVER, BORDER_SUBTLE,
    TEXT_MUTED, TEXT_PRIMARY, docker_header, int_scrub_bar, scrub_bar,
};
use crate::{ActiveTool, AppClipboard, AudioClipDrag, LelesketchApp, WorkRegion};

impl LelesketchApp {
    pub(crate) fn render_right_dock(&mut self, ui: &mut egui::Ui) {
        if !self.layout.show_right_dock
            || (!self.layout.show_color_panel
                && !self.layout.show_layers_panel
                && !self.layout.show_presets_panel)
        {
            self.layers_panel_rect = None;
            return;
        }
        let dock_w = self.layout.right_dock_width.clamp(196.0, 520.0);
        egui::Panel::right("right_dock")
            .resizable(false)
            .exact_size(dock_w)
            .frame(
                egui::Frame::NONE
                    .fill(BG_PANEL)
                    .inner_margin(egui::Margin::same(0))
                    .stroke(Stroke::new(1.0, BORDER_SUBTLE)),
            )
            .show(ui, |ui| {
                egui::Panel::left("right_dock_resize_grip")
                    .resizable(false)
                    .exact_size(5.0)
                    .frame(egui::Frame::NONE)
                    .show(ui, |ui| {
                        let (grip_rect, grip_resp) = ui.allocate_exact_size(
                            Vec2::new(5.0, ui.available_height().max(24.0)),
                            Sense::drag(),
                        );
                        let line_col = if grip_resp.hovered() || grip_resp.dragged() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                            ACCENT_BLUE
                        } else {
                            BORDER_SUBTLE
                        };
                        ui.painter().line_segment(
                            [
                                Pos2::new(grip_rect.center().x, grip_rect.top()),
                                Pos2::new(grip_rect.center().x, grip_rect.bottom()),
                            ],
                            Stroke::new(1.0, line_col),
                        );
                        if grip_resp.dragged() {
                            let max_w =
                                (ui.ctx().content_rect().width() * 0.45).clamp(240.0, 520.0);
                            self.layout.right_dock_width = (self.layout.right_dock_width
                                - grip_resp.drag_delta().x)
                                .clamp(196.0, max_w);
                        }
                        if grip_resp.drag_stopped() {
                            self.save_config();
                        }
                    });
                egui::ScrollArea::vertical()
                    .id_salt("right_dock_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if self.layout.show_color_panel {
                            self.render_color_docker(ui);
                        }
                        if self.layout.show_layers_panel {
                            self.render_layers_docker(ui);
                            let (split_rect, split_resp) = ui.allocate_exact_size(
                                Vec2::new(ui.available_width(), 6.0),
                                Sense::drag(),
                            );
                            let line_col = if split_resp.hovered() || split_resp.dragged() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
                                ACCENT_BLUE
                            } else {
                                BORDER_SUBTLE
                            };
                            ui.painter().line_segment(
                                [
                                    Pos2::new(split_rect.left() + 8.0, split_rect.center().y),
                                    Pos2::new(split_rect.right() - 8.0, split_rect.center().y),
                                ],
                                Stroke::new(1.0, line_col),
                            );
                            if split_resp.dragged() {
                                self.layout.layers_list_height = (self.layout.layers_list_height
                                    + split_resp.drag_delta().y)
                                    .clamp(84.0, 460.0);
                            }
                            if split_resp.drag_stopped() {
                                self.save_config();
                            }
                        } else {
                            self.layers_panel_rect = None;
                        }
                        if self.layout.show_presets_panel {
                            self.render_presets_docker(ui);
                        }
                    });
            });
    }

    fn render_color_docker(&mut self, ui: &mut egui::Ui) {
        docker_header(ui, self.t(TextKey::ColorSelector));
        egui::Frame::NONE
            .inner_margin(egui::Margin::symmetric(8, 6))
            .show(ui, |ui| {
                let wheel_size = (ui.available_width() - 28.0).clamp(120.0, 260.0);
                ui.vertical_centered(|ui| {
                    let mut color = self.fg_color;
                    if self.color_wheel.ui(ui, &mut color, wheel_size) {
                        self.fg_color = color;
                        if matches!(self.tool, ActiveTool::Brush | ActiveTool::Ruler) {
                            self.brush.color = color;
                        }
                    }
                });
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::splat(4.0);
                    let mut select_color: Option<Rgba> = None;
                    let mut replace_idx: Option<usize> = None;
                    let mut remove_idx: Option<usize> = None;
                    let replace_lbl = self.language.text(TextKey::ReplaceSwatch).to_owned();
                    let remove_lbl = self.language.text(TextKey::RemoveSwatch).to_owned();

                    for (idx, &swatch) in self.palette.iter().enumerate() {
                        let c =
                            Color32::from_rgba_unmultiplied(swatch.r, swatch.g, swatch.b, swatch.a);
                        let (r, resp) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::click());
                        ui.painter().rect(
                            r,
                            2.0,
                            c,
                            Stroke::new(
                                1.0,
                                if swatch == self.fg_color {
                                    ACCENT_BLUE
                                } else {
                                    BORDER_SUBTLE
                                },
                            ),
                            egui::StrokeKind::Inside,
                        );
                        if resp.clicked() {
                            select_color = Some(swatch);
                        }
                        resp.context_menu(|ui| {
                            if ui.button(&replace_lbl).clicked() {
                                replace_idx = Some(idx);
                                ui.close();
                            }
                            if self.palette.len() > 1 && ui.button(&remove_lbl).clicked() {
                                remove_idx = Some(idx);
                                ui.close();
                            }
                        });
                    }

                    let (add_r, add_resp) =
                        ui.allocate_exact_size(Vec2::splat(18.0), Sense::click());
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

                    if let Some(c) = select_color {
                        self.set_fg_color(c);
                        if self.tool == ActiveTool::Eraser {
                            self.select_tool(ActiveTool::Brush);
                        }
                    }
                    if let Some(idx) = replace_idx
                        && let Some(slot) = self.palette.get_mut(idx)
                    {
                        *slot = self.fg_color;
                        self.save_config();
                    }
                    if let Some(idx) = remove_idx
                        && self.palette.len() > 1
                        && idx < self.palette.len()
                    {
                        self.palette.remove(idx);
                        self.save_config();
                    }
                });
            });
    }

    fn render_layers_docker(&mut self, ui: &mut egui::Ui) {
        docker_header(ui, self.t(TextKey::Layers));
        let frame_resp = egui::Frame::NONE
            .inner_margin(egui::Margin::symmetric(8, 6))
            .show(ui, |ui| {
                // Blend mode + Alpha Lock / Lock row
                let (mut cur_blend, mut cur_alpha_lock, mut cur_locked, mut cur_op_pct) = self
                    .project
                    .active_layer_ref()
                    .map_or((BlendMode::Normal, false, false, 100.0), |l| {
                        (l.blend_mode, l.alpha_lock, l.locked, l.opacity * 100.0)
                    });

                ui.horizontal(|ui| {
                    let blend_label = self.language.blend_mode(cur_blend);
                    egui::ComboBox::from_id_salt("layer_blend_combo")
                        .width(108.0)
                        .selected_text(blend_label)
                        .show_ui(ui, |ui| {
                            for mode in BlendMode::ALL {
                                if ui
                                    .selectable_value(
                                        &mut cur_blend,
                                        mode,
                                        self.language.blend_mode(mode),
                                    )
                                    .changed()
                                    && let Some(layer) = self.project.active_layer_mut()
                                {
                                    let before = layer.meta_snapshot();
                                    let layer_id = layer.id;
                                    layer.blend_mode = cur_blend;
                                    let after = layer.meta_snapshot();
                                    self.push_history(HistoryEntry::LayerProps {
                                        layer_id,
                                        before,
                                        after,
                                    });
                                    self.invalidate_full_canvas();
                                }
                            }
                        });

                    if icon_button(
                        ui,
                        IconKind::AlphaLock,
                        22.0,
                        cur_alpha_lock,
                        true,
                        self.t(TextKey::AlphaLock),
                    )
                    .clicked()
                    {
                        cur_alpha_lock = !cur_alpha_lock;
                        if let Some(layer) = self.project.active_layer_mut() {
                            let before = layer.meta_snapshot();
                            let layer_id = layer.id;
                            layer.alpha_lock = cur_alpha_lock;
                            let after = layer.meta_snapshot();
                            self.push_history(HistoryEntry::LayerProps {
                                layer_id,
                                before,
                                after,
                            });
                        }
                    }

                    if icon_button(
                        ui,
                        IconKind::Lock,
                        22.0,
                        cur_locked,
                        true,
                        self.t(TextKey::LockLayer),
                    )
                    .clicked()
                    {
                        cur_locked = !cur_locked;
                        if let Some(layer) = self.project.active_layer_mut() {
                            let before = layer.meta_snapshot();
                            let layer_id = layer.id;
                            layer.locked = cur_locked;
                            let after = layer.meta_snapshot();
                            self.push_history(HistoryEntry::LayerProps {
                                layer_id,
                                before,
                                after,
                            });
                        }
                    }
                });

                ui.add_space(4.0);
                let op_txt = format!("{:.0}%", cur_op_pct);
                let bar_w = ui.available_width();
                if scrub_bar(
                    ui,
                    Vec2::new(bar_w, 20.0),
                    self.t(TextKey::Opacity),
                    &op_txt,
                    &mut cur_op_pct,
                    0.0..=100.0,
                ) {
                    let active_id = self.project.active_layer_ref().map(|l| l.id);
                    if let Some(id) = active_id
                        && self
                            .pending_opacity_edit
                            .as_ref()
                            .is_some_and(|(prev_id, _)| *prev_id != id)
                        && let Some((prev_id, before)) = self.pending_opacity_edit.take()
                        && let Some(after) = self
                            .project
                            .layers
                            .iter()
                            .find(|l| l.id == prev_id)
                            .map(|l| l.meta_snapshot())
                    {
                        self.push_history(HistoryEntry::LayerProps {
                            layer_id: prev_id,
                            before,
                            after,
                        });
                    }
                    if let Some(layer) = self.project.active_layer_mut() {
                        if self.pending_opacity_edit.is_none() {
                            self.pending_opacity_edit = Some((layer.id, layer.meta_snapshot()));
                        }
                        layer.opacity = (cur_op_pct / 100.0).clamp(0.0, 1.0);
                        self.invalidate_full_canvas();
                        self.mark_unsaved();
                    }
                }
                if !ui.input(|i| i.pointer.primary_down())
                    && let Some((layer_id, before)) = self.pending_opacity_edit.take()
                    && let Some(after) = self
                        .project
                        .layers
                        .iter()
                        .find(|l| l.id == layer_id)
                        .map(|l| l.meta_snapshot())
                {
                    self.push_history(HistoryEntry::LayerProps {
                        layer_id,
                        before,
                        after,
                    });
                }

                ui.add_space(5.0);
                let layer_count = self.project.layers.len();
                let active_layer = self.project.active_layer;
                let mut new_active = None;
                let mut toggled_vis = false;
                let mut toggled_vis_prop: Option<(
                    u64,
                    lelesketch_core::LayerMetaSnapshot,
                    lelesketch_core::LayerMetaSnapshot,
                )> = None;
                let mut start_rename: Option<usize> = None;
                let mut commit_rename = false;

                let list_w = ui.available_width();
                egui::Frame::NONE
                    .fill(BG_PANEL_DARK)
                    .stroke(Stroke::new(1.0, BORDER_SUBTLE))
                    .show(ui, |ui| {
                        let layers_h = self.layout.layers_list_height.clamp(84.0, 460.0);
                        egui::ScrollArea::vertical()
                            .id_salt("layers_scroll")
                            .min_scrolled_height(layers_h.min(126.0))
                            .max_height(layers_h)
                            .show(ui, |ui| {
                                ui.spacing_mut().item_spacing.y = 0.0;
                                for idx in (0..layer_count).rev() {
                                    if self.renaming_layer == Some(idx) {
                                        let resp = ui.add_sized(
                                            [list_w - 4.0, 26.0],
                                            egui::TextEdit::singleline(&mut self.rename_buffer),
                                        );
                                        if resp.lost_focus()
                                            || ui.input(|i| i.key_pressed(egui::Key::Enter))
                                        {
                                            commit_rename = true;
                                        }
                                        continue;
                                    }

                                    let layer = &mut self.project.layers[idx];
                                    let is_selected = idx == active_layer;
                                    let (row_rect, row_resp) = ui.allocate_exact_size(
                                        Vec2::new(list_w - 2.0, 28.0),
                                        Sense::click(),
                                    );
                                    let bg = if is_selected {
                                        ACCENT_ROW
                                    } else if row_resp.hovered() {
                                        BG_WIDGET_HOVER
                                    } else {
                                        BG_PANEL_DARK
                                    };
                                    let painter = ui.painter();
                                    painter.rect_filled(row_rect, 0.0, bg);
                                    if is_selected {
                                        let accent_strip = Rect::from_min_size(
                                            row_rect.min,
                                            Vec2::new(3.0, row_rect.height()),
                                        );
                                        painter.rect_filled(accent_strip, 0.0, ACCENT_BLUE);
                                    }
                                    painter.line_segment(
                                        [
                                            Pos2::new(row_rect.left(), row_rect.bottom()),
                                            Pos2::new(row_rect.right(), row_rect.bottom()),
                                        ],
                                        Stroke::new(1.0, BORDER_SUBTLE),
                                    );

                                    let eye_zone = Rect::from_min_size(
                                        row_rect.min + Vec2::new(6.0, 4.0),
                                        Vec2::splat(20.0),
                                    );
                                    let eye_icon = if layer.visible {
                                        IconKind::EyeOpen
                                    } else {
                                        IconKind::EyeClosed
                                    };
                                    paint_icon(
                                        painter,
                                        eye_zone.shrink(2.0),
                                        eye_icon,
                                        TEXT_PRIMARY,
                                    );

                                    let thumb = Rect::from_min_size(
                                        Pos2::new(eye_zone.right() + 6.0, row_rect.top() + 5.0),
                                        Vec2::splat(18.0),
                                    );
                                    painter.rect_filled(thumb, 1.0, Color32::WHITE);
                                    painter.rect_stroke(
                                        thumb,
                                        1.0,
                                        Stroke::new(1.0, BORDER_SUBTLE),
                                        egui::StrokeKind::Outside,
                                    );

                                    let flags = match (layer.alpha_lock, layer.locked) {
                                        (true, true) => " [A·L]",
                                        (true, false) => " [A]",
                                        (false, true) => " [L]",
                                        (false, false) => "",
                                    };
                                    painter.text(
                                        Pos2::new(thumb.right() + 7.0, row_rect.center().y),
                                        egui::Align2::LEFT_CENTER,
                                        format!("{}{flags}", layer.name),
                                        egui::FontId::proportional(11.5),
                                        TEXT_PRIMARY,
                                    );
                                    painter.text(
                                        Pos2::new(row_rect.right() - 7.0, row_rect.center().y),
                                        egui::Align2::RIGHT_CENTER,
                                        format!("{}%", (layer.opacity * 100.0).round() as u32),
                                        egui::FontId::monospace(10.5),
                                        TEXT_MUTED,
                                    );

                                    if row_resp.double_clicked() {
                                        start_rename = Some(idx);
                                    } else if row_resp.clicked() {
                                        if row_resp
                                            .interact_pointer_pos()
                                            .is_some_and(|p| eye_zone.expand(3.0).contains(p))
                                        {
                                            let before = layer.meta_snapshot();
                                            layer.visible = !layer.visible;
                                            let after = layer.meta_snapshot();
                                            toggled_vis_prop = Some((layer.id, before, after));
                                            toggled_vis = true;
                                        } else {
                                            new_active = Some(idx);
                                        }
                                    }

                                    let mut ctx_action: Option<u8> = None;
                                    let can_paste_layer =
                                        matches!(self.clipboard, Some(AppClipboard::Layer(_)));
                                    row_resp.context_menu(|ui| {
                                        if ui.button(self.language.text(TextKey::Rename)).clicked()
                                        {
                                            ctx_action = Some(1);
                                            ui.close();
                                        }
                                        if ui.button(self.language.text(TextKey::Copy)).clicked() {
                                            ctx_action = Some(7);
                                            ui.close();
                                        }
                                        if ui
                                            .add_enabled(
                                                can_paste_layer,
                                                egui::Button::new(
                                                    self.language.text(TextKey::Paste),
                                                ),
                                            )
                                            .clicked()
                                        {
                                            ctx_action = Some(8);
                                            ui.close();
                                        }
                                        if ui
                                            .button(self.language.text(TextKey::DuplicateLayer))
                                            .clicked()
                                        {
                                            ctx_action = Some(2);
                                            ui.close();
                                        }
                                        if idx > 0
                                            && ui
                                                .button(self.language.text(TextKey::MergeDown))
                                                .clicked()
                                        {
                                            ctx_action = Some(3);
                                            ui.close();
                                        }
                                        if ui
                                            .button(self.language.text(TextKey::ClearLayer))
                                            .clicked()
                                        {
                                            ctx_action = Some(4);
                                            ui.close();
                                        }
                                        if ui
                                            .button(self.language.text(TextKey::FlipHorizontal))
                                            .clicked()
                                        {
                                            ctx_action = Some(5);
                                            ui.close();
                                        }
                                        if layer_count > 1
                                            && ui
                                                .button(self.language.text(TextKey::DeleteLayer))
                                                .clicked()
                                        {
                                            ctx_action = Some(6);
                                            ui.close();
                                        }
                                    });
                                    if let Some(action) = ctx_action {
                                        self.project.active_layer = idx;
                                        match action {
                                            1 => start_rename = Some(idx),
                                            2 => {
                                                if let Some(entry) =
                                                    self.project.duplicate_active_layer()
                                                {
                                                    self.push_history(entry);
                                                    toggled_vis = true;
                                                }
                                            }
                                            3 => {
                                                if let Some(entry) =
                                                    self.project.merge_active_layer_down()
                                                {
                                                    self.push_history(entry);
                                                    toggled_vis = true;
                                                }
                                            }
                                            4 => {
                                                if let Some(delta) = self.project.clear_active_cel()
                                                {
                                                    self.push_history(delta);
                                                    toggled_vis = true;
                                                }
                                            }
                                            5 => {
                                                if let Some(delta) =
                                                    self.project.flip_active_cel(true)
                                                {
                                                    self.push_history(delta);
                                                    toggled_vis = true;
                                                }
                                            }
                                            6 => {
                                                if let Some(entry) =
                                                    self.project.delete_active_layer()
                                                {
                                                    self.push_history(entry);
                                                    toggled_vis = true;
                                                }
                                            }
                                            7 => self.copy_active_layer(),
                                            8 => self.paste_clipboard(),
                                            _ => {}
                                        }
                                    }
                                }
                            });
                    });

                if let Some((layer_id, before, after)) = toggled_vis_prop {
                    self.push_history(HistoryEntry::LayerProps {
                        layer_id,
                        before,
                        after,
                    });
                }

                if commit_rename && let Some(idx) = self.renaming_layer.take() {
                    let trimmed = self.rename_buffer.trim();
                    if !trimmed.is_empty()
                        && let Some(layer) = self.project.layers.get_mut(idx)
                    {
                        let before = layer.meta_snapshot();
                        let layer_id = layer.id;
                        layer.name = trimmed.to_owned();
                        let after = layer.meta_snapshot();
                        self.push_history(HistoryEntry::LayerProps {
                            layer_id,
                            before,
                            after,
                        });
                    }
                }
                if let Some(idx) = start_rename
                    && let Some(layer) = self.project.layers.get(idx)
                {
                    self.rename_buffer = layer.name.clone();
                    self.renaming_layer = Some(idx);
                }

                if let Some(idx) = new_active {
                    self.commit_floating_transform();
                    self.project.active_layer = idx;
                    self.invalidate_full_canvas();
                } else if toggled_vis {
                    self.mark_unsaved();
                    self.invalidate_full_canvas();
                }

                ui.add_space(5.0);
                ui.horizontal(|ui| {
                    let layer_prefix = self.t(TextKey::LayerDefaultName);
                    if icon_button(
                        ui,
                        IconKind::Plus,
                        23.0,
                        false,
                        true,
                        self.t(TextKey::AddLayer),
                    )
                    .clicked()
                    {
                        self.commit_floating_transform();
                        let entry = self.project.add_layer(layer_prefix);
                        self.push_history(entry);
                        self.invalidate_full_canvas();
                    }
                    if icon_button(
                        ui,
                        IconKind::Duplicate,
                        23.0,
                        false,
                        true,
                        self.t(TextKey::DuplicateLayer),
                    )
                    .clicked()
                    {
                        self.commit_floating_transform();
                        if let Some(entry) = self.project.duplicate_active_layer() {
                            self.push_history(entry);
                        }
                        self.invalidate_full_canvas();
                    }
                    if icon_button(
                        ui,
                        IconKind::MergeDown,
                        23.0,
                        false,
                        self.project.active_layer > 0,
                        self.t(TextKey::MergeDown),
                    )
                    .clicked()
                    {
                        self.commit_floating_transform();
                        if let Some(entry) = self.project.merge_active_layer_down() {
                            self.push_history(entry);
                            self.invalidate_full_canvas();
                        }
                    }
                    if icon_button(
                        ui,
                        IconKind::ArrowUp,
                        23.0,
                        false,
                        self.project.active_layer + 1 < layer_count,
                        self.t(TextKey::MoveLayerUp),
                    )
                    .clicked()
                        && let Some(entry) = self.project.move_active_layer_up()
                    {
                        self.push_history(entry);
                        self.invalidate_full_canvas();
                    }
                    if icon_button(
                        ui,
                        IconKind::ArrowDown,
                        23.0,
                        false,
                        self.project.active_layer > 0,
                        self.t(TextKey::MoveLayerDown),
                    )
                    .clicked()
                        && let Some(entry) = self.project.move_active_layer_down()
                    {
                        self.push_history(entry);
                        self.invalidate_full_canvas();
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if icon_button(
                            ui,
                            IconKind::Trash,
                            23.0,
                            false,
                            layer_count > 1,
                            self.t(TextKey::DeleteLayer),
                        )
                        .clicked()
                        {
                            self.commit_floating_transform();
                            if let Some(entry) = self.project.delete_active_layer() {
                                self.push_history(entry);
                            }
                            self.invalidate_full_canvas();
                        }
                    });
                });
            });
        let layers_rect = frame_resp.response.rect;
        self.layers_panel_rect = Some(layers_rect);
        if ui.input(|i| {
            (i.pointer.primary_pressed() || i.pointer.secondary_pressed())
                && i.pointer
                    .interact_pos()
                    .is_some_and(|p| layers_rect.contains(p))
        }) {
            self.last_region = WorkRegion::Layers;
        }
    }

    fn render_presets_docker(&mut self, ui: &mut egui::Ui) {
        docker_header(ui, self.t(TextKey::BrushPresets));
        egui::Frame::NONE
            .inner_margin(egui::Margin::symmetric(8, 6))
            .show(ui, |ui| {
                let presets = [
                    (BrushPreset::Pencil, TextKey::PresetPencil),
                    (BrushPreset::InkPen, TextKey::PresetInk),
                    (BrushPreset::SoftAirbrush, TextKey::PresetSoft),
                    (BrushPreset::Marker, TextKey::PresetMarker),
                ];
                let card_w = ((ui.available_width() - 6.0) * 0.5).max(80.0);
                egui::Grid::new("brush_presets_grid")
                    .num_columns(2)
                    .spacing([6.0, 6.0])
                    .show(ui, |ui| {
                        for (idx, (preset, label_key)) in presets.iter().enumerate() {
                            let selected = self.active_preset == Some(*preset)
                                && self.tool == ActiveTool::Brush;
                            if paint_preset_tile(ui, *preset, self.t(*label_key), card_w, selected)
                                .clicked()
                            {
                                preset.apply(&mut self.brush);
                                self.brush.color = self.fg_color;
                                self.active_preset = Some(*preset);
                                self.select_tool(ActiveTool::Brush);
                            }
                            if idx % 2 == 1 {
                                ui.end_row();
                            }
                        }
                    });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let pix_label = self.t(TextKey::Pixelated);
                    let pix_tip = self.t(TextKey::PixelatedTooltip);
                    ui.checkbox(&mut self.brush.pixelated, pix_label)
                        .on_hover_text(pix_tip);
                });
            });
    }

    pub(crate) fn render_timeline_panel(&mut self, ui: &mut egui::Ui) {
        if !self.layout.animation_enabled {
            self.timeline_panel_rect = None;
            if self.is_playing {
                self.is_playing = false;
                self.stop_audio_playback();
            }
            return;
        }
        let max_tl = (ui.ctx().content_rect().height() * 0.65).clamp(180.0, 480.0);
        let tl_h = self.layout.timeline_height.clamp(104.0, max_tl);
        let panel_resp = egui::Panel::bottom("timeline_dock")
            .resizable(false)
            .exact_size(tl_h)
            .frame(
                egui::Frame::NONE
                    .fill(BG_PANEL)
                    .inner_margin(egui::Margin::same(0))
                    .stroke(Stroke::new(1.0, BORDER_SUBTLE)),
            )
            .show(ui, |ui| {
                // Explicit top resize handle (avoids egui resizable Panel feedback loop)
                let (grip_rect, grip_resp) = ui.allocate_exact_size(
                    Vec2::new(ui.available_width().max(40.0), 5.0),
                    Sense::drag(),
                );
                let grip_col = if grip_resp.hovered() || grip_resp.dragged() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
                    ACCENT_BLUE
                } else {
                    BORDER_SUBTLE
                };
                ui.painter().line_segment(
                    [
                        Pos2::new(grip_rect.left(), grip_rect.center().y),
                        Pos2::new(grip_rect.right(), grip_rect.center().y),
                    ],
                    Stroke::new(1.0, grip_col),
                );
                if grip_resp.dragged() {
                    self.layout.timeline_height = (self.layout.timeline_height
                        - grip_resp.drag_delta().y)
                        .clamp(104.0, max_tl);
                }
                if grip_resp.drag_stopped() {
                    self.save_config();
                }

                // Header / transport bar
                egui::Frame::NONE
                    .fill(BG_PANEL)
                    .inner_margin(egui::Margin::symmetric(8, 5))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(self.t(TextKey::Timeline))
                                    .size(11.5)
                                    .color(TEXT_MUTED),
                            );
                            ui.separator();

                            if icon_button(
                                ui,
                                IconKind::PrevFrame,
                                22.0,
                                false,
                                true,
                                self.t(TextKey::PrevFrame),
                            )
                            .clicked()
                            {
                                self.commit_floating_transform();
                                self.is_playing = false;
                                self.project.step_prev_frame();
                                self.invalidate_full_canvas();
                            }

                            let play_icon = if self.is_playing {
                                IconKind::Pause
                            } else {
                                IconKind::Play
                            };
                            let play_tip = if self.is_playing {
                                self.t(TextKey::Pause)
                            } else {
                                self.t(TextKey::Play)
                            };
                            if icon_button(ui, play_icon, 22.0, self.is_playing, true, play_tip)
                                .clicked()
                            {
                                self.toggle_playback();
                            }

                            if icon_button(
                                ui,
                                IconKind::NextFrame,
                                22.0,
                                false,
                                true,
                                self.t(TextKey::NextFrame),
                            )
                            .clicked()
                            {
                                self.commit_floating_transform();
                                self.is_playing = false;
                                self.project.step_next_frame();
                                self.invalidate_full_canvas();
                            }

                            ui.separator();
                            let fps_txt = format!("{:.0}", self.project.fps);
                            if scrub_bar(
                                ui,
                                Vec2::new(88.0, 22.0),
                                self.t(TextKey::Fps),
                                &fps_txt,
                                &mut self.project.fps,
                                1.0..=60.0,
                            ) {
                                self.mark_unsaved();
                            }

                            let hold_label = self.t(TextKey::Hold);
                            let active_frame = self.project.active_frame;
                            let mut hold_changed = false;
                            if let Some(hold) = self.project.frame_holds.get_mut(active_frame) {
                                let hold_txt = format!("{hold}x");
                                hold_changed = int_scrub_bar(
                                    ui,
                                    Vec2::new(92.0, 22.0),
                                    hold_label,
                                    &hold_txt,
                                    hold,
                                    1..=24,
                                );
                            }
                            if hold_changed {
                                self.mark_unsaved();
                            }

                            ui.separator();
                            if ui
                                .add(
                                    egui::Button::new(self.t(TextKey::AddFrame))
                                        .min_size(Vec2::new(0.0, 22.0)),
                                )
                                .clicked()
                            {
                                self.commit_floating_transform();
                                self.is_playing = false;
                                let entry = self.project.add_frame_after_active();
                                self.push_history(entry);
                                self.invalidate_full_canvas();
                            }
                            if ui
                                .add(
                                    egui::Button::new(self.t(TextKey::NewKeyframe))
                                        .min_size(Vec2::new(0.0, 22.0)),
                                )
                                .clicked()
                            {
                                self.commit_floating_transform();
                                self.is_playing = false;
                                if let Some(entry) = self.project.insert_blank_keyframe() {
                                    self.push_history(entry);
                                }
                                self.invalidate_full_canvas();
                            }
                            if ui
                                .add(
                                    egui::Button::new(self.t(TextKey::DuplicateFrame))
                                        .min_size(Vec2::new(0.0, 22.0)),
                                )
                                .clicked()
                            {
                                self.commit_floating_transform();
                                self.is_playing = false;
                                let entry = self.project.duplicate_active_frame();
                                self.push_history(entry);
                                self.invalidate_full_canvas();
                            }
                            let can_delete = self.project.frame_count() > 1;
                            if ui
                                .add_enabled(
                                    can_delete,
                                    egui::Button::new(self.t(TextKey::DeleteFrame))
                                        .min_size(Vec2::new(0.0, 22.0)),
                                )
                                .clicked()
                            {
                                self.commit_floating_transform();
                                self.is_playing = false;
                                self.audio_player.stop();
                                if let Some(entry) = self.project.delete_active_frame() {
                                    self.push_history(entry);
                                }
                                self.invalidate_full_canvas();
                            }

                            ui.separator();
                            let loop_lbl = self.t(TextKey::LoopLabel);
                            if ui
                                .toggle_value(&mut self.project.loop_enabled, loop_lbl)
                                .changed()
                            {
                                self.mark_unsaved();
                            }
                            let sound_lbl = self.t(TextKey::SoundPanel);
                            ui.toggle_value(&mut self.sound_panel_open, sound_lbl);

                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.label(
                                        egui::RichText::new(self.t(TextKey::DragHoldHint))
                                            .size(10.5)
                                            .color(TEXT_MUTED),
                                    );
                                },
                            );
                        });
                    });

                if self.sound_panel_open {
                    egui::Panel::bottom("timeline_sound_strip")
                        .frame(egui::Frame::NONE)
                        .show(ui, |ui| {
                            self.render_sound_controls_strip(ui);
                        });
                }

                // Multi-layer dope-sheet timeline + aligned Sound Track grid
                egui::Frame::NONE
                    .fill(BG_PANEL_DARK)
                    .stroke(Stroke::new(1.0, BORDER_SUBTLE))
                    .show(ui, |ui| {
                        let grid_avail_h = ui.available_height().max(48.0);
                        let label_col_w = 108.0;
                        let cell_unit_w = 32.0;
                        let ruler_h = 20.0;
                        let sound_row_h = if self.sound_panel_open { 44.0 } else { 0.0 };
                        let row_h = 24.0;
                        let layer_count = self.project.layers.len();
                        let total_ticks: u32 =
                            self.project.frame_holds.iter().map(|&h| h.max(1)).sum();
                        let display_cols = (total_ticks + 2).max(24);
                        let grid_w = (label_col_w + display_cols as f32 * cell_unit_w)
                            .max(ui.available_width());
                        let total_h =
                            (ruler_h + sound_row_h + (layer_count as f32 * row_h).max(48.0))
                                .max(grid_avail_h);

                        egui::ScrollArea::both()
                            .id_salt("timeline_grid_scroll")
                            .auto_shrink([false, false])
                            .max_height(grid_avail_h)
                            .show(ui, |ui| {
                                let (grid_rect, resp) = ui.allocate_exact_size(
                                    Vec2::new(grid_w, total_h),
                                    Sense::click_and_drag(),
                                );

                                // Ruler, Sound track & column geometry
                                let ruler_rect = Rect::from_min_size(
                                    grid_rect.min,
                                    Vec2::new(grid_rect.width(), ruler_h),
                                );
                                let audio_rect = Rect::from_min_size(
                                    Pos2::new(grid_rect.left(), ruler_rect.bottom()),
                                    Vec2::new(grid_rect.width(), sound_row_h),
                                );
                                let layers_top = audio_rect.bottom();
                                let label_col = Rect::from_min_size(
                                    grid_rect.min,
                                    Vec2::new(label_col_w, grid_rect.height()),
                                );
                                let tracks_left = grid_rect.left() + label_col_w;

                                // Compute frame x-offsets
                                let mut frame_spans: Vec<(usize, f32, f32, u32)> =
                                    Vec::with_capacity(self.project.frame_count());
                                let mut cursor_tick: u32 = 0;
                                for (f_idx, &hold) in self.project.frame_holds.iter().enumerate() {
                                    let h = hold.max(1);
                                    let x = tracks_left + cursor_tick as f32 * cell_unit_w;
                                    let w = h as f32 * cell_unit_w;
                                    frame_spans.push((f_idx, x, w, cursor_tick + 1));
                                    cursor_tick += h;
                                }
                                let add_slot_x = tracks_left + cursor_tick as f32 * cell_unit_w;

                                // Interactive timeline drag handling (Ruler scrub / Audio clip move & trim / Drag-to-Hold / Drag-to-Reorder)
                                let primary_down = ui.input(|i| i.pointer.primary_down());
                                let pointer_pos = ui.input(|i| i.pointer.interact_pos());
                                let px_per_sec = self.project.fps.max(1.0) * cell_unit_w;

                                if resp.drag_started_by(egui::PointerButton::Primary)
                                    && let Some(pos) = pointer_pos
                                {
                                    if ruler_rect.contains(pos) && pos.x >= tracks_left {
                                        self.timeline_scrubbing = true;
                                    } else if self.sound_panel_open
                                        && audio_rect.contains(pos)
                                        && pos.x >= tracks_left
                                    {
                                        if let Some(audio) = &self.project.audio {
                                            let clip_x = tracks_left
                                                + audio.offset_frames as f32 * cell_unit_w;
                                            let clip_w = (audio.clipped_duration_secs() as f32
                                                * px_per_sec)
                                                .max(16.0);
                                            let clip_right = clip_x + clip_w;
                                            if (pos.x - clip_x).abs() <= 7.0 {
                                                self.audio_clip_drag = Some((
                                                    AudioClipDrag::TrimIn,
                                                    pos.x,
                                                    audio.effective_start_secs(),
                                                ));
                                            } else if (pos.x - clip_right).abs() <= 7.0 {
                                                self.audio_clip_drag = Some((
                                                    AudioClipDrag::TrimOut,
                                                    pos.x,
                                                    audio.effective_end_secs(),
                                                ));
                                            } else {
                                                self.audio_clip_drag = Some((
                                                    AudioClipDrag::MoveOffset(audio.offset_frames),
                                                    pos.x,
                                                    0.0,
                                                ));
                                            }
                                        }
                                    } else if pos.x >= tracks_left && pos.y >= layers_top {
                                        // Check right-edge resize handles first
                                        let mut hit_hold = None;
                                        let mut hit_body = None;
                                        for &(f_idx, fx, fw, _) in &frame_spans {
                                            let right_edge = fx + fw;
                                            if (pos.x - right_edge).abs() <= 6.5 {
                                                hit_hold = Some((
                                                    f_idx,
                                                    pos.x,
                                                    self.project.frame_holds[f_idx].max(1),
                                                ));
                                                break;
                                            } else if pos.x >= fx && pos.x < right_edge {
                                                hit_body = Some(f_idx);
                                            }
                                        }
                                        if let Some(drag) = hit_hold {
                                            self.timeline_hold_drag = Some(drag);
                                            self.is_playing = false;
                                            self.stop_audio_playback();
                                        } else if let Some(f_idx) = hit_body {
                                            self.timeline_reorder_drag = Some(f_idx);
                                            self.is_playing = false;
                                            self.stop_audio_playback();
                                        }
                                    }
                                }

                                if let Some((mode, start_x, orig_val)) = self.audio_clip_drag
                                    && primary_down
                                    && let Some(pos) = pointer_pos
                                {
                                    let dx = pos.x - start_x;
                                    let mut audio_dirty = false;
                                    if let Some(audio) = &mut self.project.audio {
                                        let raw_dur = audio.duration_secs();
                                        match mode {
                                            AudioClipDrag::MoveOffset(orig_offset) => {
                                                let delta_frames =
                                                    (dx / cell_unit_w).round() as i32;
                                                let next_offset =
                                                    (orig_offset + delta_frames).clamp(-600, 600);
                                                if next_offset != audio.offset_frames {
                                                    audio.offset_frames = next_offset;
                                                    audio_dirty = true;
                                                }
                                                ui.ctx()
                                                    .set_cursor_icon(egui::CursorIcon::Grabbing);
                                            }
                                            AudioClipDrag::TrimIn => {
                                                let max_in =
                                                    (audio.effective_end_secs() - 0.05).max(0.0);
                                                let delta_s = f64::from(dx) / f64::from(px_per_sec);
                                                let next_in =
                                                    (orig_val + delta_s).clamp(0.0, max_in);
                                                if (next_in - audio.trim_start_secs).abs() > 1e-4 {
                                                    audio.trim_start_secs = next_in;
                                                    audio_dirty = true;
                                                }
                                                ui.ctx().set_cursor_icon(
                                                    egui::CursorIcon::ResizeHorizontal,
                                                );
                                            }
                                            AudioClipDrag::TrimOut => {
                                                let min_out = (audio.effective_start_secs() + 0.05)
                                                    .min(raw_dur);
                                                let delta_s = f64::from(dx) / f64::from(px_per_sec);
                                                let next_out =
                                                    (orig_val + delta_s).clamp(min_out, raw_dur);
                                                let next_end = if (next_out - raw_dur).abs() < 0.01
                                                {
                                                    None
                                                } else {
                                                    Some(next_out)
                                                };
                                                if next_end != audio.trim_end_secs {
                                                    audio.trim_end_secs = next_end;
                                                    audio_dirty = true;
                                                }
                                                ui.ctx().set_cursor_icon(
                                                    egui::CursorIcon::ResizeHorizontal,
                                                );
                                            }
                                        }
                                    }
                                    if audio_dirty {
                                        self.mark_unsaved();
                                    }
                                }

                                if self.timeline_scrubbing
                                    && primary_down
                                    && let Some(pos) = pointer_pos
                                {
                                    for &(f_idx, fx, fw, _) in &frame_spans {
                                        if pos.x >= fx && pos.x < fx + fw {
                                            if self.project.active_frame != f_idx {
                                                self.commit_floating_transform();
                                                self.is_playing = false;
                                                self.project.active_frame = f_idx;
                                                self.scrub_audio_at_frame(f_idx);
                                                self.invalidate_full_canvas();
                                            }
                                            break;
                                        }
                                    }
                                }

                                if let Some((f_idx, start_x, orig_hold)) = self.timeline_hold_drag
                                    && primary_down
                                    && let Some(pos) = pointer_pos
                                {
                                    let delta_ticks =
                                        ((pos.x - start_x) / cell_unit_w).round() as i32;
                                    let new_hold =
                                        (orig_hold as i32 + delta_ticks).clamp(1, 24) as u32;
                                    let mut hold_changed = false;
                                    if let Some(slot) = self.project.frame_holds.get_mut(f_idx)
                                        && *slot != new_hold
                                    {
                                        *slot = new_hold;
                                        hold_changed = true;
                                    }
                                    if hold_changed {
                                        self.mark_unsaved();
                                    }
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                                }

                                let mut reorder_hover_target: Option<usize> = None;
                                if let Some(from_idx) = self.timeline_reorder_drag
                                    && let Some(pos) = pointer_pos
                                {
                                    for &(f_idx, fx, fw, _) in &frame_spans {
                                        if pos.x >= fx && pos.x < fx + fw {
                                            reorder_hover_target = Some(f_idx);
                                            break;
                                        }
                                    }
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                                    if !primary_down {
                                        if let Some(to_idx) = reorder_hover_target
                                            && to_idx != from_idx
                                        {
                                            self.commit_floating_transform();
                                            if let Some(entry) =
                                                self.project.move_frame(from_idx, to_idx)
                                            {
                                                self.push_history(entry);
                                            }
                                            self.invalidate_full_canvas();
                                        }
                                        self.timeline_reorder_drag = None;
                                    }
                                }

                                if !primary_down {
                                    if let Some((f_idx, _, orig_hold)) =
                                        self.timeline_hold_drag.take()
                                        && let Some(&after_hold) =
                                            self.project.frame_holds.get(f_idx)
                                        && after_hold != orig_hold
                                    {
                                        self.push_history(HistoryEntry::FrameHold {
                                            frame_idx: f_idx,
                                            before_hold: orig_hold,
                                            after_hold,
                                        });
                                    }
                                    self.timeline_scrubbing = false;
                                    self.timeline_reorder_drag = None;
                                    self.audio_clip_drag = None;
                                }

                                // Recompute spans if hold drag changed frame_holds this frame
                                let mut frame_spans: Vec<(usize, f32, f32, u32)> =
                                    Vec::with_capacity(self.project.frame_count());
                                let mut cursor_tick: u32 = 0;
                                for (f_idx, &hold) in self.project.frame_holds.iter().enumerate() {
                                    let h = hold.max(1);
                                    let x = tracks_left + cursor_tick as f32 * cell_unit_w;
                                    let w = h as f32 * cell_unit_w;
                                    frame_spans.push((f_idx, x, w, cursor_tick + 1));
                                    cursor_tick += h;
                                }

                                let painter = ui.painter();
                                painter.rect_filled(ruler_rect, 0.0, BG_PANEL);
                                painter.line_segment(
                                    [
                                        Pos2::new(ruler_rect.left(), ruler_rect.bottom()),
                                        Pos2::new(ruler_rect.right(), ruler_rect.bottom()),
                                    ],
                                    Stroke::new(1.0, BORDER_SUBTLE),
                                );

                                painter.rect_filled(label_col, 0.0, BG_PANEL);
                                painter.line_segment(
                                    [
                                        Pos2::new(label_col.right(), label_col.top()),
                                        Pos2::new(label_col.right(), label_col.bottom()),
                                    ],
                                    Stroke::new(1.0, BORDER_SUBTLE),
                                );

                                for tick in 0..display_cols {
                                    let x = tracks_left + tick as f32 * cell_unit_w;
                                    painter.line_segment(
                                        [
                                            Pos2::new(x, grid_rect.top()),
                                            Pos2::new(x, grid_rect.bottom()),
                                        ],
                                        Stroke::new(1.0, Color32::from_rgb(40, 44, 52)),
                                    );
                                    painter.text(
                                        Pos2::new(x + cell_unit_w * 0.5, ruler_rect.center().y),
                                        egui::Align2::CENTER_CENTER,
                                        format!("{}", tick + 1),
                                        egui::FontId::monospace(10.0),
                                        TEXT_MUTED,
                                    );
                                }

                                if let Some(&(_, px, _, tick_num)) =
                                    frame_spans.get(self.project.active_frame)
                                {
                                    let head_rect = Rect::from_min_size(
                                        Pos2::new(px + 1.0, grid_rect.top() + 1.0),
                                        Vec2::new(cell_unit_w - 2.0, ruler_h - 2.0),
                                    );
                                    painter.rect_filled(head_rect, 1.0, ACCENT_BLUE);
                                    painter.text(
                                        head_rect.center(),
                                        egui::Align2::CENTER_CENTER,
                                        format!("{tick_num}"),
                                        egui::FontId::monospace(10.0),
                                        Color32::from_rgb(16, 20, 24),
                                    );
                                }

                                let hover_pos = resp.hover_pos();
                                let mut clicked_target: Option<(usize, usize)> = None;
                                let mut clicked_ruler_frame: Option<usize> = None;
                                let mut clicked_audio_import = false;

                                if resp.clicked()
                                    && let Some(pos) = resp.interact_pointer_pos()
                                {
                                    if ruler_rect.contains(pos) && pos.x >= tracks_left {
                                        for &(f_idx, fx, fw, _) in &frame_spans {
                                            if pos.x >= fx && pos.x < fx + fw {
                                                clicked_ruler_frame = Some(f_idx);
                                                break;
                                            }
                                        }
                                    } else if self.sound_panel_open
                                        && audio_rect.contains(pos)
                                        && pos.x >= tracks_left
                                    {
                                        if self.project.audio.is_none() {
                                            clicked_audio_import = true;
                                        } else {
                                            for &(f_idx, fx, fw, _) in &frame_spans {
                                                if pos.x >= fx && pos.x < fx + fw {
                                                    clicked_ruler_frame = Some(f_idx);
                                                    break;
                                                }
                                            }
                                        }
                                    }
                                }

                                if self.sound_panel_open {
                                    paint_audio_track_row(
                                        painter,
                                        audio_rect,
                                        (label_col_w, cell_unit_w),
                                        self.project.fps,
                                        self.project.audio.as_ref(),
                                        self.t(TextKey::SoundPanel),
                                        self.t(TextKey::NoAudioLoaded),
                                    );
                                }

                                for (row_pos, layer_idx) in (0..layer_count).rev().enumerate() {
                                    let layer = &self.project.layers[layer_idx];
                                    let row_top = layers_top + row_pos as f32 * row_h;
                                    let row_rect = Rect::from_min_size(
                                        Pos2::new(grid_rect.left(), row_top),
                                        Vec2::new(grid_rect.width(), row_h),
                                    );
                                    let is_active_layer = layer_idx == self.project.active_layer;

                                    if is_active_layer {
                                        painter.rect_filled(
                                            Rect::from_min_size(
                                                Pos2::new(grid_rect.left(), row_top),
                                                Vec2::new(label_col_w - 1.0, row_h),
                                            ),
                                            0.0,
                                            ACCENT_ROW,
                                        );
                                    }
                                    painter.text(
                                        Pos2::new(grid_rect.left() + 8.0, row_rect.center().y),
                                        egui::Align2::LEFT_CENTER,
                                        &layer.name,
                                        egui::FontId::proportional(11.0),
                                        if is_active_layer {
                                            Color32::WHITE
                                        } else {
                                            TEXT_MUTED
                                        },
                                    );
                                    painter.line_segment(
                                        [
                                            Pos2::new(row_rect.left(), row_rect.bottom()),
                                            Pos2::new(row_rect.right(), row_rect.bottom()),
                                        ],
                                        Stroke::new(1.0, Color32::from_rgb(40, 44, 52)),
                                    );

                                    for &(f_idx, fx, fw, _) in &frame_spans {
                                        let cell_rect = Rect::from_min_size(
                                            Pos2::new(fx + 1.0, row_top + 2.0),
                                            Vec2::new((fw - 2.0).max(16.0), row_h - 4.0),
                                        );
                                        let is_cur =
                                            is_active_layer && f_idx == self.project.active_frame;
                                        let is_key = layer.has_keyframe(f_idx);
                                        let resolved = layer.resolved_cel(f_idx);
                                        let has_ink =
                                            resolved.is_some_and(|(_, buf)| buf.has_ink());
                                        let hold = self.project.frame_holds[f_idx].max(1);

                                        let cell_fill = if is_cur {
                                            ACCENT_ROW
                                        } else if f_idx == self.project.active_frame {
                                            Color32::from_rgb(38, 46, 56)
                                        } else if has_ink {
                                            BG_WIDGET
                                        } else {
                                            Color32::from_rgb(32, 35, 41)
                                        };
                                        let cell_border = if is_cur {
                                            Stroke::new(1.2, ACCENT_BLUE)
                                        } else {
                                            Stroke::new(1.0, BORDER_SUBTLE)
                                        };
                                        painter.rect(
                                            cell_rect,
                                            1.0,
                                            cell_fill,
                                            cell_border,
                                            egui::StrokeKind::Inside,
                                        );

                                        // Right-edge hold resize grip indicator
                                        let edge_hovered = hover_pos.is_some_and(|hp| {
                                            (hp.x - (fx + fw)).abs() <= 6.0 && hp.y >= layers_top
                                        });
                                        if edge_hovered
                                            || self.timeline_hold_drag.is_some_and(|d| d.0 == f_idx)
                                        {
                                            painter.line_segment(
                                                [
                                                    Pos2::new(
                                                        cell_rect.right() - 1.0,
                                                        cell_rect.top() + 2.0,
                                                    ),
                                                    Pos2::new(
                                                        cell_rect.right() - 1.0,
                                                        cell_rect.bottom() - 2.0,
                                                    ),
                                                ],
                                                Stroke::new(2.0, ACCENT_BLUE),
                                            );
                                            ui.ctx().set_cursor_icon(
                                                egui::CursorIcon::ResizeHorizontal,
                                            );
                                        }

                                        if is_key {
                                            let dot_c = Pos2::new(
                                                cell_rect.left() + cell_unit_w * 0.5 - 1.0,
                                                cell_rect.center().y,
                                            );
                                            if has_ink {
                                                painter.circle_filled(
                                                    dot_c,
                                                    3.8,
                                                    if is_cur { ACCENT_BLUE } else { TEXT_PRIMARY },
                                                );
                                            } else {
                                                painter.circle_stroke(
                                                    dot_c,
                                                    3.4,
                                                    Stroke::new(1.2, TEXT_MUTED),
                                                );
                                            }
                                        } else if resolved.is_some() {
                                            painter.line_segment(
                                                [
                                                    Pos2::new(
                                                        cell_rect.left() + 4.0,
                                                        cell_rect.center().y,
                                                    ),
                                                    Pos2::new(
                                                        cell_rect.right() - 4.0,
                                                        cell_rect.center().y,
                                                    ),
                                                ],
                                                Stroke::new(1.5, Color32::from_rgb(110, 122, 140)),
                                            );
                                        }

                                        if hold > 1 && is_active_layer {
                                            painter.text(
                                                Pos2::new(
                                                    cell_rect.right() - 5.0,
                                                    cell_rect.center().y,
                                                ),
                                                egui::Align2::RIGHT_CENTER,
                                                format!("×{hold}"),
                                                egui::FontId::monospace(9.5),
                                                TEXT_MUTED,
                                            );
                                        }

                                        if (resp.clicked() || resp.secondary_clicked())
                                            && let Some(pos) = resp.interact_pointer_pos()
                                            && cell_rect.contains(pos)
                                        {
                                            clicked_target = Some((layer_idx, f_idx));
                                        }
                                    }

                                    // Quick '+' cell at the end of the active layer track
                                    if is_active_layer {
                                        let plus_rect = Rect::from_min_size(
                                            Pos2::new(add_slot_x + 2.0, row_top + 2.0),
                                            Vec2::new(cell_unit_w - 4.0, row_h - 4.0),
                                        );
                                        let plus_hover =
                                            hover_pos.is_some_and(|hp| plus_rect.contains(hp));
                                        painter.rect(
                                            plus_rect,
                                            2.0,
                                            if plus_hover {
                                                BG_WIDGET_HOVER
                                            } else {
                                                Color32::from_rgb(34, 38, 45)
                                            },
                                            Stroke::new(
                                                1.0,
                                                if plus_hover {
                                                    ACCENT_BLUE
                                                } else {
                                                    BORDER_SUBTLE
                                                },
                                            ),
                                            egui::StrokeKind::Inside,
                                        );
                                        painter.text(
                                            plus_rect.center(),
                                            egui::Align2::CENTER_CENTER,
                                            "+",
                                            egui::FontId::proportional(13.0),
                                            TEXT_PRIMARY,
                                        );
                                        if resp.clicked()
                                            && let Some(pos) = resp.interact_pointer_pos()
                                            && plus_rect.contains(pos)
                                        {
                                            clicked_ruler_frame = Some(usize::MAX);
                                        }
                                    }
                                }

                                // Reorder insertion marker
                                if let Some(target_idx) = reorder_hover_target
                                    && let Some(&(_, tx, _, _)) = frame_spans.get(target_idx)
                                {
                                    painter.line_segment(
                                        [
                                            Pos2::new(tx, layers_top),
                                            Pos2::new(tx, grid_rect.bottom()),
                                        ],
                                        Stroke::new(2.0, ACCENT_BLUE),
                                    );
                                }

                                // Playhead vertical line spanning ruler, sound track, and layers
                                if let Some(&(_, px, _, _)) =
                                    frame_spans.get(self.project.active_frame)
                                {
                                    painter.line_segment(
                                        [
                                            Pos2::new(px + 0.5, ruler_rect.bottom()),
                                            Pos2::new(px + 0.5, grid_rect.bottom()),
                                        ],
                                        Stroke::new(
                                            1.2,
                                            Color32::from_rgba_unmultiplied(61, 174, 233, 175),
                                        ),
                                    );
                                }

                                if clicked_audio_import {
                                    self.import_audio_dialog();
                                } else if clicked_ruler_frame == Some(usize::MAX) {
                                    self.commit_floating_transform();
                                    self.is_playing = false;
                                    self.stop_audio_playback();
                                    self.project.active_frame = self.project.frame_count() - 1;
                                    let entry = self.project.add_frame_after_active();
                                    self.push_history(entry);
                                    self.invalidate_full_canvas();
                                } else if let Some(f_idx) = clicked_ruler_frame {
                                    self.commit_floating_transform();
                                    self.is_playing = false;
                                    self.stop_audio_playback();
                                    self.project.active_frame = f_idx;
                                    self.scrub_audio_at_frame(f_idx);
                                    self.invalidate_full_canvas();
                                } else if let Some((l_idx, f_idx)) = clicked_target {
                                    self.commit_floating_transform();
                                    self.is_playing = false;
                                    self.stop_audio_playback();
                                    self.project.active_layer = l_idx;
                                    self.project.active_frame = f_idx;
                                    self.scrub_audio_at_frame(f_idx);
                                    self.invalidate_full_canvas();
                                }

                                let can_paste_frame =
                                    matches!(self.clipboard, Some(AppClipboard::Frame { .. }));
                                resp.context_menu(|ui| {
                                    if ui.button(self.t(TextKey::Copy)).clicked() {
                                        self.copy_active_frame();
                                        ui.close();
                                    }
                                    if ui
                                        .add_enabled(
                                            can_paste_frame,
                                            egui::Button::new(self.t(TextKey::Paste)),
                                        )
                                        .clicked()
                                    {
                                        self.paste_clipboard();
                                        ui.close();
                                    }
                                    ui.separator();
                                    if ui.button(self.t(TextKey::NewKeyframe)).clicked() {
                                        if let Some(entry) = self.project.insert_blank_keyframe() {
                                            self.push_history(entry);
                                        }
                                        self.invalidate_full_canvas();
                                        ui.close();
                                    }
                                    if ui.button(self.t(TextKey::AddFrame)).clicked() {
                                        let entry = self.project.add_frame_after_active();
                                        self.push_history(entry);
                                        self.invalidate_full_canvas();
                                        ui.close();
                                    }
                                    if ui.button(self.t(TextKey::DuplicateFrame)).clicked() {
                                        let entry = self.project.duplicate_active_frame();
                                        self.push_history(entry);
                                        self.invalidate_full_canvas();
                                        ui.close();
                                    }
                                    if ui.button(self.t(TextKey::ClearLayer)).clicked() {
                                        if let Some(delta) = self.project.clear_active_cel() {
                                            self.push_history(delta);
                                            self.invalidate_full_canvas();
                                        }
                                        ui.close();
                                    }
                                    if self.project.frame_count() > 1
                                        && ui.button(self.t(TextKey::DeleteFrame)).clicked()
                                    {
                                        if let Some(entry) = self.project.delete_active_frame() {
                                            self.push_history(entry);
                                        }
                                        self.invalidate_full_canvas();
                                        ui.close();
                                    }
                                });
                            });
                    });
            });
        let tl_rect = panel_resp.response.rect;
        self.timeline_panel_rect = Some(tl_rect);
        if ui.input(|i| {
            (i.pointer.primary_pressed() || i.pointer.secondary_pressed())
                && i.pointer
                    .interact_pos()
                    .is_some_and(|p| tl_rect.contains(p))
        }) {
            self.last_region = WorkRegion::Timeline;
        }
    }

    fn render_sound_controls_strip(&mut self, ui: &mut egui::Ui) {
        egui::Frame::NONE
            .fill(BG_PANEL)
            .inner_margin(egui::Margin::symmetric(8, 5))
            .stroke(Stroke::new(1.0, BORDER_SUBTLE))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        egui::RichText::new(self.t(TextKey::SoundPanel))
                            .strong()
                            .size(11.5)
                            .color(ACCENT_BLUE),
                    );
                    if ui
                        .add(
                            egui::Button::new(self.t(TextKey::ImportAudio))
                                .min_size(Vec2::new(0.0, 21.0)),
                        )
                        .clicked()
                    {
                        self.import_audio_dialog();
                    }

                    let mut remove_audio = false;
                    let mut audio_changed = false;
                    let has_audio = self.project.audio.is_some();
                    let active_frame = self.project.active_frame as i32;
                    let fps = self.project.fps.max(1.0);

                    if has_audio {
                        let preview_lbl = self.t(TextKey::AudioPreview);
                        if ui
                            .add(
                                egui::Button::new(preview_lbl)
                                    .selected(self.audio_previewing)
                                    .min_size(Vec2::new(0.0, 21.0)),
                            )
                            .clicked()
                        {
                            self.toggle_audio_preview();
                        }

                        let scrub_lbl = self.t(TextKey::AudioScrub);
                        ui.toggle_value(&mut self.audio_scrubbing, scrub_lbl);
                    }

                    let mute_lbl = self.t(TextKey::Mute);
                    let vol_lbl = self.t(TextKey::Volume);
                    let align_lbl = self.t(TextKey::AudioAlignFrame);
                    let offset_lbl = self.t(TextKey::AudioOffset);
                    let in_lbl = self.t(TextKey::AudioTrimIn);
                    let out_lbl = self.t(TextKey::AudioTrimOut);
                    let reset_trim_lbl = self.t(TextKey::AudioResetTrim);
                    let remove_lbl = self.t(TextKey::RemoveAudio);
                    let empty_lbl = self.t(TextKey::NoAudioLoaded);

                    if let Some(audio) = &mut self.project.audio {
                        ui.separator();
                        let raw_dur = audio.duration_secs();
                        let clip_dur = audio.clipped_duration_secs();
                        ui.label(
                            egui::RichText::new(format!("{} ({clip_dur:.2}s)", audio.name))
                                .size(11.0)
                                .color(TEXT_PRIMARY),
                        );

                        if ui
                            .add(egui::Button::new(align_lbl).min_size(Vec2::new(0.0, 21.0)))
                            .clicked()
                        {
                            audio.offset_frames = active_frame;
                            audio_changed = true;
                        }

                        if ui.toggle_value(&mut audio.muted, mute_lbl).changed() {
                            audio_changed = true;
                        }

                        let mut vol_pct = audio.volume * 100.0;
                        let vol_txt = format!("{:.0}%", vol_pct);
                        if scrub_bar(
                            ui,
                            Vec2::new(102.0, 21.0),
                            vol_lbl,
                            &vol_txt,
                            &mut vol_pct,
                            0.0..=150.0,
                        ) {
                            audio.volume = (vol_pct / 100.0).clamp(0.0, 1.5);
                            audio_changed = true;
                        }

                        ui.label(egui::RichText::new(offset_lbl).size(11.0).color(TEXT_MUTED));
                        if ui
                            .add(
                                egui::DragValue::new(&mut audio.offset_frames)
                                    .range(-600..=600)
                                    .suffix("f"),
                            )
                            .changed()
                        {
                            audio_changed = true;
                        }
                        let offset_s = f64::from(audio.offset_frames) / f64::from(fps);
                        ui.label(
                            egui::RichText::new(format!("({offset_s:+.2}s)"))
                                .monospace()
                                .size(10.5)
                                .color(TEXT_MUTED),
                        );

                        ui.separator();
                        ui.label(egui::RichText::new(in_lbl).size(11.0).color(TEXT_MUTED));
                        let max_in = (audio.effective_end_secs() - 0.05).max(0.0);
                        if ui
                            .add(
                                egui::DragValue::new(&mut audio.trim_start_secs)
                                    .range(0.0..=max_in)
                                    .speed(0.02)
                                    .suffix("s"),
                            )
                            .changed()
                        {
                            audio_changed = true;
                        }

                        ui.label(egui::RichText::new(out_lbl).size(11.0).color(TEXT_MUTED));
                        let min_out = (audio.effective_start_secs() + 0.05).min(raw_dur);
                        let mut out_val = audio.effective_end_secs();
                        if ui
                            .add(
                                egui::DragValue::new(&mut out_val)
                                    .range(min_out..=raw_dur)
                                    .speed(0.02)
                                    .suffix("s"),
                            )
                            .changed()
                        {
                            audio.trim_end_secs = if (out_val - raw_dur).abs() < 0.01 {
                                None
                            } else {
                                Some(out_val)
                            };
                            audio_changed = true;
                        }

                        if (audio.trim_start_secs > 0.001 || audio.trim_end_secs.is_some())
                            && ui
                                .add(
                                    egui::Button::new(reset_trim_lbl)
                                        .min_size(Vec2::new(0.0, 21.0)),
                                )
                                .clicked()
                        {
                            audio.reset_trim();
                            audio_changed = true;
                        }

                        if ui
                            .add(egui::Button::new(remove_lbl).min_size(Vec2::new(0.0, 21.0)))
                            .clicked()
                        {
                            remove_audio = true;
                        }
                    } else {
                        ui.separator();
                        ui.label(egui::RichText::new(empty_lbl).size(11.0).color(TEXT_MUTED));
                    }

                    if remove_audio {
                        self.stop_audio_playback();
                        self.project.audio = None;
                        audio_changed = true;
                    }
                    if audio_changed {
                        self.mark_unsaved();
                    }
                });
            });
    }
}

fn paint_audio_track_row(
    painter: &egui::Painter,
    audio_rect: Rect,
    track_geom: (f32, f32),
    fps: f32,
    audio: Option<&AudioTrack>,
    title: &str,
    empty_hint: &str,
) {
    let (label_col_w, cell_unit_w) = track_geom;
    let tracks_left = audio_rect.left() + label_col_w;
    painter.rect_filled(
        Rect::from_min_size(
            audio_rect.min,
            Vec2::new(label_col_w - 1.0, audio_rect.height()),
        ),
        0.0,
        Color32::from_rgb(28, 36, 44),
    );
    let track_title = if audio.is_some_and(|a| a.muted) {
        format!("{title} [M]")
    } else {
        title.to_owned()
    };
    painter.text(
        Pos2::new(audio_rect.left() + 8.0, audio_rect.center().y),
        egui::Align2::LEFT_CENTER,
        track_title,
        egui::FontId::proportional(11.0),
        ACCENT_BLUE,
    );
    painter.line_segment(
        [
            Pos2::new(audio_rect.left(), audio_rect.bottom()),
            Pos2::new(audio_rect.right(), audio_rect.bottom()),
        ],
        Stroke::new(1.0, BORDER_SUBTLE),
    );

    let lane_rect = Rect::from_min_max(
        Pos2::new(tracks_left, audio_rect.top() + 2.0),
        Pos2::new(audio_rect.right(), audio_rect.bottom() - 2.0),
    );

    let Some(track) = audio else {
        painter.text(
            Pos2::new(lane_rect.left() + 8.0, lane_rect.center().y),
            egui::Align2::LEFT_CENTER,
            empty_hint,
            egui::FontId::proportional(10.5),
            TEXT_MUTED,
        );
        return;
    };

    let px_per_sec = fps.max(1.0) * cell_unit_w;
    let offset_px = track.offset_frames as f32 * cell_unit_w;
    let clip_x = tracks_left + offset_px;
    let clip_w = (track.clipped_duration_secs() as f32 * px_per_sec).max(16.0);
    let clip_rect = Rect::from_min_size(
        Pos2::new(clip_x, lane_rect.top()),
        Vec2::new(clip_w, lane_rect.height()),
    );
    let visible_clip = clip_rect.intersect(lane_rect);
    if !visible_clip.is_positive() {
        return;
    }

    let bg = if track.muted {
        Color32::from_rgb(42, 44, 50)
    } else {
        Color32::from_rgb(22, 50, 66)
    };
    let border = if track.muted {
        BORDER_SUBTLE
    } else {
        ACCENT_BLUE
    };
    painter.rect(
        visible_clip,
        2.0,
        bg,
        Stroke::new(1.0, border),
        egui::StrokeKind::Inside,
    );

    // Subtle header & center baseline
    let wave_top = visible_clip.top() + 13.0;
    let wave_rect = Rect::from_min_max(Pos2::new(visible_clip.left(), wave_top), visible_clip.max);
    let mid_y = wave_rect.center().y;
    painter.line_segment(
        [
            Pos2::new(visible_clip.left(), mid_y),
            Pos2::new(visible_clip.right(), mid_y),
        ],
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(102, 204, 245, 40)),
    );

    let clip_label = format!(
        "{} ({:.1}s, {:+}f)",
        track.name,
        track.clipped_duration_secs(),
        track.offset_frames
    );
    painter.text(
        Pos2::new(visible_clip.left() + 6.0, visible_clip.top() + 6.5),
        egui::Align2::LEFT_CENTER,
        clip_label,
        egui::FontId::proportional(9.5),
        TEXT_PRIMARY,
    );

    let half_h = (wave_rect.height() * 0.45).max(2.0);
    let wave_color = if track.muted {
        TEXT_MUTED
    } else {
        Color32::from_rgb(102, 204, 245)
    };
    let gain = track.volume.clamp(0.0, 1.5);
    let start_trim_s = track.effective_start_secs() as f32;
    let px_start = visible_clip.left().floor() as i32;
    let px_end = visible_clip.right().ceil() as i32;

    for px in px_start..px_end {
        let secs = start_trim_s + ((px as f32 + 0.5) - clip_x) / px_per_sec;
        if secs < 0.0 {
            continue;
        }
        let bucket = (secs * PEAKS_PER_SECOND as f32).floor() as usize;
        if let Some(&(min_v, max_v)) = track.peaks.get(bucket) {
            let y0 = mid_y - (max_v * gain).clamp(-1.0, 1.0) * half_h;
            let y1 = mid_y - (min_v * gain).clamp(-1.0, 1.0) * half_h;
            let x = px as f32 + 0.5;
            painter.line_segment(
                [Pos2::new(x, y0), Pos2::new(x, y1.max(y0 + 1.0))],
                Stroke::new(1.0, wave_color),
            );
        }
    }

    // Left / right trim edge grip markers
    for edge_x in [clip_rect.left() + 1.5, clip_rect.right() - 1.5] {
        if edge_x >= lane_rect.left() && edge_x <= lane_rect.right() {
            painter.line_segment(
                [
                    Pos2::new(edge_x, clip_rect.top() + 3.0),
                    Pos2::new(edge_x, clip_rect.bottom() - 3.0),
                ],
                Stroke::new(2.0, border),
            );
        }
    }
}

fn paint_preset_tile(
    ui: &mut egui::Ui,
    preset: BrushPreset,
    label: &str,
    width: f32,
    selected: bool,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 44.0), Sense::click());
    let bg = if selected {
        ACCENT_ROW
    } else if response.hovered() {
        BG_WIDGET_HOVER
    } else {
        BG_WIDGET
    };
    let border = if selected { ACCENT_BLUE } else { BORDER_SUBTLE };
    let painter = ui.painter();
    painter.rect(
        rect,
        2.0,
        bg,
        Stroke::new(1.0, border),
        egui::StrokeKind::Inside,
    );

    let preview_rect = Rect::from_min_size(
        rect.min + Vec2::new(4.0, 4.0),
        Vec2::new(rect.width() - 8.0, 20.0),
    );
    painter.rect_filled(preview_rect, 1.0, Color32::from_rgb(232, 234, 238));
    let (stroke_w, alpha) = match preset {
        BrushPreset::Pencil => (1.5, 200),
        BrushPreset::InkPen => (2.6, 255),
        BrushPreset::SoftAirbrush => (7.0, 85),
        BrushPreset::Marker => (5.2, 165),
    };
    let pts: Vec<Pos2> = (0..=14)
        .map(|i| {
            let t = i as f32 / 14.0;
            let x = preview_rect.left() + 8.0 + t * (preview_rect.width() - 16.0);
            let y = preview_rect.center().y - (t * std::f32::consts::TAU).sin() * 4.5;
            Pos2::new(x, y)
        })
        .collect();
    painter.add(egui::Shape::line(
        pts,
        Stroke::new(stroke_w, Color32::from_rgba_unmultiplied(28, 30, 36, alpha)),
    ));

    painter.text(
        Pos2::new(rect.center().x, rect.bottom() - 9.5),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::proportional(10.5),
        if selected {
            Color32::WHITE
        } else {
            TEXT_PRIMARY
        },
    );

    response
}
