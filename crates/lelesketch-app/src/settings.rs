//! Settings window with Shortcuts, Layout, Pen & Pressure, and General preferences.

use eframe::egui::{self, Color32, CornerRadius, Key, Pos2, Rect, Sense, Stroke, Vec2};
use lelesketch_core::{Language, PressureMode, TextKey};

use crate::LelesketchApp;
use crate::shortcuts::{
    AppAction, KeyBinding, LayoutConfig, PenConfig, ShortcutMap, default_palette,
};
use crate::theme::{self, BaseTheme, ThemeConfig};
use crate::updater::{UpdateStatus, apply_staged_update_and_restart};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum SettingsTab {
    #[default]
    Shortcuts,
    Layout,
    Appearance,
    Pen,
    General,
}

impl LelesketchApp {
    pub(crate) fn render_settings_window(&mut self, ctx: &egui::Context) {
        if !self.settings_open {
            self.rebinding_action = None;
            return;
        }

        // Capture key when waiting for a new shortcut binding.
        if let Some(target_action) = self.rebinding_action {
            let captured = ctx.input(|i| {
                for ev in &i.raw.events {
                    if let egui::Event::Key {
                        key,
                        pressed: true,
                        repeat: false,
                        modifiers,
                        ..
                    } = ev
                    {
                        return Some((*key, *modifiers));
                    }
                }
                None
            });
            if let Some((key, mods)) = captured {
                if key == Key::Escape && mods.is_none() {
                    self.rebinding_action = None;
                } else {
                    let binding =
                        KeyBinding::new(key, mods.ctrl || mods.mac_cmd, mods.shift, mods.alt);
                    self.shortcuts.rebind(target_action, binding);
                    self.rebinding_action = None;
                    self.save_config();
                }
            }
        }

        let mut open = self.settings_open;
        let title = self.t(TextKey::Settings).to_owned();
        egui::Window::new(title)
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_size(Vec2::new(540.0, 560.0))
            .frame(
                egui::Frame::NONE
                    .fill(theme::bg_panel())
                    .stroke(Stroke::new(1.0, theme::border_subtle()))
                    .corner_radius(CornerRadius::same(3))
                    .inner_margin(egui::Margin::same(10)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if ui
                        .selectable_label(
                            self.settings_tab == SettingsTab::Shortcuts,
                            self.t(TextKey::ShortcutsTab),
                        )
                        .clicked()
                    {
                        self.settings_tab = SettingsTab::Shortcuts;
                    }
                    if ui
                        .selectable_label(
                            self.settings_tab == SettingsTab::Layout,
                            self.t(TextKey::LayoutTab),
                        )
                        .clicked()
                    {
                        self.settings_tab = SettingsTab::Layout;
                        self.rebinding_action = None;
                    }
                    if ui
                        .selectable_label(
                            self.settings_tab == SettingsTab::Appearance,
                            self.t(TextKey::AppearanceTab),
                        )
                        .clicked()
                    {
                        self.settings_tab = SettingsTab::Appearance;
                        self.rebinding_action = None;
                    }
                    if ui
                        .selectable_label(
                            self.settings_tab == SettingsTab::Pen,
                            self.t(TextKey::PenTab),
                        )
                        .clicked()
                    {
                        self.settings_tab = SettingsTab::Pen;
                        self.rebinding_action = None;
                    }
                    if ui
                        .selectable_label(
                            self.settings_tab == SettingsTab::General,
                            self.t(TextKey::GeneralTab),
                        )
                        .clicked()
                    {
                        self.settings_tab = SettingsTab::General;
                        self.rebinding_action = None;
                    }
                });
                ui.separator();

                match self.settings_tab {
                    SettingsTab::Shortcuts => self.render_shortcuts_tab(ui),
                    SettingsTab::Layout => self.render_layout_tab(ui),
                    SettingsTab::Appearance => self.render_appearance_tab(ui),
                    SettingsTab::Pen => self.render_pen_tab(ui),
                    SettingsTab::General => self.render_general_tab(ui),
                }
            });

        self.settings_open = open;
        if !open {
            self.rebinding_action = None;
        }
    }

    fn render_shortcuts_tab(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let hint = self.t(TextKey::SearchShortcuts);
            ui.add_sized(
                [ui.available_width() - 130.0, 24.0],
                egui::TextEdit::singleline(&mut self.shortcut_filter).hint_text(hint),
            );
            if ui.button(self.t(TextKey::ResetDefaults)).clicked() {
                self.shortcuts = ShortcutMap::default();
                self.rebinding_action = None;
                self.save_config();
            }
        });
        ui.add_space(6.0);

        let filter = self.shortcut_filter.trim().to_lowercase();
        let row_w = ui.available_width();

        egui::Frame::NONE
            .fill(theme::bg_panel_dark())
            .stroke(Stroke::new(1.0, theme::border_subtle()))
            .inner_margin(egui::Margin::same(4))
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("shortcuts_scroll")
                    .max_height(400.0)
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 3.0;
                        for &action in &AppAction::ALL {
                            let label = self.t(action.label_key());
                            let key_text = self.shortcuts.label(action);
                            if !filter.is_empty()
                                && !label.to_lowercase().contains(&filter)
                                && !key_text.to_lowercase().contains(&filter)
                            {
                                continue;
                            }

                            let is_waiting = self.rebinding_action == Some(action);
                            egui::Frame::NONE
                                .fill(if is_waiting {
                                    theme::accent_row()
                                } else {
                                    theme::bg_widget()
                                })
                                .stroke(Stroke::new(
                                    1.0,
                                    if is_waiting {
                                        theme::accent()
                                    } else {
                                        theme::border_subtle()
                                    },
                                ))
                                .corner_radius(CornerRadius::same(2))
                                .inner_margin(egui::Margin::symmetric(8, 4))
                                .show(ui, |ui| {
                                    ui.set_width(row_w - 28.0);
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            egui::RichText::new(label)
                                                .size(12.0)
                                                .color(theme::text_primary()),
                                        );
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                let btn_text = if is_waiting {
                                                    self.t(TextKey::PressKeyPrompt).to_owned()
                                                } else {
                                                    key_text
                                                };
                                                let btn = egui::Button::new(
                                                    egui::RichText::new(btn_text)
                                                        .monospace()
                                                        .size(11.5)
                                                        .color(if is_waiting {
                                                            Color32::WHITE
                                                        } else {
                                                            theme::text_muted()
                                                        }),
                                                )
                                                .min_size(Vec2::new(124.0, 22.0));
                                                if ui.add(btn).clicked() {
                                                    self.rebinding_action = if is_waiting {
                                                        None
                                                    } else {
                                                        Some(action)
                                                    };
                                                }
                                            },
                                        );
                                    });
                                });
                        }
                    });
            });
    }

    fn render_layout_tab(&mut self, ui: &mut egui::Ui) {
        let mut changed = false;

        let mut anim_on = self.layout.animation_enabled;
        if ui
            .checkbox(&mut anim_on, self.t(TextKey::AnimationTools))
            .changed()
        {
            self.layout.animation_enabled = anim_on;
            if !anim_on {
                self.is_playing = false;
                self.stop_audio_playback();
            }
            self.invalidate_full_canvas();
            changed = true;
        }

        let mut draw_only = !self.layout.animation_enabled;
        if ui
            .checkbox(&mut draw_only, self.t(TextKey::DrawingOnlyMode))
            .changed()
        {
            self.layout.animation_enabled = !draw_only;
            if draw_only {
                self.is_playing = false;
                self.stop_audio_playback();
            }
            self.invalidate_full_canvas();
            changed = true;
        }

        ui.add_space(8.0);
        ui.separator();
        ui.add_space(6.0);

        let lbl_tool = self.t(TextKey::ShowToolDock);
        let lbl_right = self.t(TextKey::ShowRightDock);
        let lbl_color = self.t(TextKey::ShowColorPanel);
        let lbl_layers = self.t(TextKey::ShowLayersPanel);
        let lbl_presets = self.t(TextKey::ShowPresetsPanel);
        let lbl_status = self.t(TextKey::ShowStatusBar);

        changed |= ui
            .checkbox(&mut self.layout.show_tool_dock, lbl_tool)
            .changed();
        changed |= ui
            .checkbox(&mut self.layout.show_right_dock, lbl_right)
            .changed();

        ui.add_enabled_ui(self.layout.show_right_dock, |ui| {
            ui.indent("right_subpanels_indent", |ui| {
                changed |= ui
                    .checkbox(&mut self.layout.show_color_panel, lbl_color)
                    .changed();
                changed |= ui
                    .checkbox(&mut self.layout.show_layers_panel, lbl_layers)
                    .changed();
                changed |= ui
                    .checkbox(&mut self.layout.show_presets_panel, lbl_presets)
                    .changed();
            });
        });

        changed |= ui
            .checkbox(&mut self.layout.show_status_bar, lbl_status)
            .changed();

        ui.add_space(8.0);
        ui.label(
            egui::RichText::new(self.t(TextKey::ResizeHint))
                .size(11.0)
                .color(theme::text_muted()),
        );

        ui.add_space(10.0);
        if ui.button(self.t(TextKey::ResetLayout)).clicked() {
            self.layout = LayoutConfig::default();
            self.invalidate_full_canvas();
            changed = true;
        }

        if changed {
            self.save_config();
        }
    }

    fn render_pen_tab(&mut self, ui: &mut egui::Ui) {
        let mut changed = false;

        ui.horizontal(|ui| {
            ui.label(self.t(TextKey::PressureSource));
            let mode_txt = self.language.pressure_mode(self.brush.pressure_mode);
            egui::ComboBox::from_id_salt("settings_pressure_mode")
                .width(150.0)
                .selected_text(mode_txt)
                .show_ui(ui, |ui| {
                    for mode in PressureMode::ALL {
                        if ui
                            .selectable_value(
                                &mut self.brush.pressure_mode,
                                mode,
                                self.language.pressure_mode(mode),
                            )
                            .changed()
                        {
                            changed = true;
                        }
                    }
                });
        });

        ui.add_space(6.0);
        let lbl_targets = self.t(TextKey::PressureTargets);
        let lbl_size = self.t(TextKey::BrushSize);
        let lbl_opacity = self.t(TextKey::Opacity);
        let lbl_hardness = self.t(TextKey::PressureHardness);
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(format!("{lbl_targets}:"))
                    .size(12.0)
                    .color(theme::text_muted()),
            );
            changed |= ui
                .checkbox(&mut self.brush.pressure_size, lbl_size)
                .changed();
            changed |= ui
                .checkbox(&mut self.brush.pressure_opacity, lbl_opacity)
                .changed();
            changed |= ui
                .checkbox(&mut self.brush.pressure_hardness, lbl_hardness)
                .changed();
        });

        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(self.t(TextKey::PressureCurve))
                    .size(12.0)
                    .color(theme::text_primary()),
            );
            if ui.small_button(self.t(TextKey::CurveSoft)).clicked() {
                self.brush.pressure_gamma = 0.65;
                changed = true;
            }
            if ui.small_button(self.t(TextKey::CurveLinear)).clicked() {
                self.brush.pressure_gamma = 1.0;
                changed = true;
            }
            if ui.small_button(self.t(TextKey::CurveHeavy)).clicked() {
                self.brush.pressure_gamma = 1.55;
                changed = true;
            }
        });

        changed |= ui
            .add(
                egui::Slider::new(&mut self.brush.pressure_gamma, 0.30..=2.50)
                    .fixed_decimals(2)
                    .text("Gamma"),
            )
            .changed();

        let mut min_size_pct = self.brush.pressure_min_size * 100.0;
        if ui
            .add(
                egui::Slider::new(&mut min_size_pct, 2.0..=100.0)
                    .fixed_decimals(0)
                    .suffix("%")
                    .text(self.t(TextKey::PressureMinSize)),
            )
            .changed()
        {
            self.brush.pressure_min_size = (min_size_pct / 100.0).clamp(0.02, 1.0);
            changed = true;
        }

        let mut min_op_pct = self.brush.pressure_min_opacity * 100.0;
        if ui
            .add(
                egui::Slider::new(&mut min_op_pct, 2.0..=100.0)
                    .fixed_decimals(0)
                    .suffix("%")
                    .text(self.t(TextKey::PressureMinOpacity)),
            )
            .changed()
        {
            self.brush.pressure_min_opacity = (min_op_pct / 100.0).clamp(0.02, 1.0);
            changed = true;
        }

        let mut smooth_pct = self.brush.pressure_smoothing * 100.0;
        if ui
            .add(
                egui::Slider::new(&mut smooth_pct, 0.0..=85.0)
                    .fixed_decimals(0)
                    .suffix("%")
                    .text(self.t(TextKey::PressureSmoothing)),
            )
            .changed()
        {
            self.brush.pressure_smoothing = (smooth_pct / 100.0).clamp(0.0, 0.85);
            changed = true;
        }

        ui.add_space(8.0);
        ui.label(
            egui::RichText::new(self.t(TextKey::PressureTestPad))
                .size(11.5)
                .color(theme::text_muted()),
        );
        ui.add_space(4.0);

        ui.horizontal(|ui| {
            // Sensitivity curve preview box
            let (curve_rect, _) = ui.allocate_exact_size(Vec2::new(112.0, 112.0), Sense::hover());
            let painter = ui.painter();
            painter.rect(
                curve_rect,
                3.0,
                theme::bg_panel_dark(),
                Stroke::new(1.0, theme::border_subtle()),
                egui::StrokeKind::Inside,
            );
            let inner = curve_rect.shrink(10.0);
            painter.line_segment(
                [inner.left_bottom(), inner.right_top()],
                Stroke::new(1.0, Color32::from_rgb(70, 76, 90)),
            );
            let mut pts = Vec::with_capacity(25);
            for step in 0..=24 {
                let x = step as f32 / 24.0;
                let y = self.brush.curved_pressure(x);
                pts.push(Pos2::new(
                    inner.left() + x * inner.width(),
                    inner.bottom() - y * inner.height(),
                ));
            }
            painter.add(egui::Shape::line(pts, Stroke::new(2.0, theme::accent())));
            let (raw_p, out_p) = self.pen_test_pressure;
            let dot = Pos2::new(
                inner.left() + raw_p.clamp(0.0, 1.0) * inner.width(),
                inner.bottom() - out_p.clamp(0.0, 1.0) * inner.height(),
            );
            painter.circle_filled(dot, 3.5, Color32::WHITE);

            // Live drawing test pad
            let pad_w = ui.available_width().max(140.0);
            let (pad_rect, pad_resp) =
                ui.allocate_exact_size(Vec2::new(pad_w, 112.0), Sense::click_and_drag());
            let pad_painter = ui.painter_at(pad_rect);
            pad_painter.rect(
                pad_rect,
                3.0,
                theme::bg_panel_dark(),
                Stroke::new(
                    1.0,
                    if pad_resp.dragged() {
                        theme::accent()
                    } else {
                        theme::border_subtle()
                    },
                ),
                egui::StrokeKind::Inside,
            );

            if pad_resp.drag_started() {
                self.pen_test_trail.clear();
            }
            if pad_resp.dragged()
                && let Some(pos) = pad_resp.interact_pointer_pos()
                && pad_rect.contains(pos)
            {
                let touch_force = ui
                    .input(|i| {
                        i.raw.events.iter().rev().find_map(|ev| match ev {
                            egui::Event::Touch { force: Some(f), .. } => Some(*f),
                            _ => None,
                        })
                    })
                    .or_else(|| self.stylus_monitor.recent_pressure());
                let speed = pad_resp.drag_delta().length() / ui.input(|i| i.stable_dt).max(0.004);
                let vel_p = (1.0 - (speed / 1800.0).clamp(0.0, 0.78)).clamp(0.20, 1.0);
                let raw = match self.brush.pressure_mode {
                    PressureMode::Off => 1.0,
                    PressureMode::Pen => touch_force.unwrap_or(1.0),
                    PressureMode::Velocity => vel_p,
                    PressureMode::Auto => touch_force.unwrap_or(vel_p),
                }
                .clamp(0.02, 1.0);
                let out = self.brush.curved_pressure(raw);
                self.pen_test_pressure = (raw, out);
                let rel = (pos - pad_rect.min) / pad_rect.size().max(Vec2::splat(1.0));
                self.pen_test_trail.push((Pos2::new(rel.x, rel.y), out));
                if self.pen_test_trail.len() > 200 {
                    self.pen_test_trail.remove(0);
                }
            }

            for pair in self.pen_test_trail.windows(2) {
                let (a_rel, _) = pair[0];
                let (b_rel, p_b) = pair[1];
                let a = pad_rect.min
                    + Vec2::new(a_rel.x * pad_rect.width(), a_rel.y * pad_rect.height());
                let b = pad_rect.min
                    + Vec2::new(b_rel.x * pad_rect.width(), b_rel.y * pad_rect.height());
                let min_s = self.brush.pressure_min_size.clamp(0.02, 1.0);
                let stroke_w = if self.brush.pressure_size {
                    14.0 * (min_s + (1.0 - min_s) * p_b)
                } else {
                    8.0
                };
                let alpha = if self.brush.pressure_opacity {
                    let min_o = self.brush.pressure_min_opacity.clamp(0.02, 1.0);
                    ((min_o + (1.0 - min_o) * p_b) * 255.0).round() as u8
                } else {
                    235
                };
                pad_painter.line_segment(
                    [a, b],
                    Stroke::new(
                        stroke_w.max(1.2),
                        Color32::from_rgba_unmultiplied(110, 200, 245, alpha),
                    ),
                );
            }

            let stats = format!(
                "{}: {:.0}%  ·  {}: {:.0}%",
                self.t(TextKey::PressureRaw),
                self.pen_test_pressure.0 * 100.0,
                self.t(TextKey::PressureApplied),
                self.pen_test_pressure.1 * 100.0
            );
            let _ = Rect::NOTHING;
            pad_painter.text(
                Pos2::new(pad_rect.left() + 6.0, pad_rect.bottom() - 6.0),
                egui::Align2::LEFT_BOTTOM,
                stats,
                egui::FontId::monospace(10.0),
                theme::text_muted(),
            );
        });

        ui.add_space(8.0);
        if ui.button(self.t(TextKey::ResetPenDefaults)).clicked() {
            PenConfig::default().apply_to(&mut self.brush);
            changed = true;
        }

        if changed {
            self.save_config();
        }
    }

    fn render_general_tab(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(self.t(TextKey::Language));
            if ui
                .selectable_label(self.language == Language::En, "English (EN)")
                .clicked()
            {
                self.language = Language::En;
                self.save_config();
            }
            if ui
                .selectable_label(self.language == Language::PtBr, "Português (PT-BR)")
                .clicked()
            {
                self.language = Language::PtBr;
                self.save_config();
            }
        });

        ui.add_space(10.0);
        if ui.button(self.t(TextKey::ResetPalette)).clicked() {
            self.palette = default_palette();
            self.save_config();
        }

        ui.add_space(12.0);
        ui.separator();
        ui.add_space(6.0);
        ui.label(
            egui::RichText::new(self.t(TextKey::UsageStatsTitle))
                .strong()
                .size(13.0)
                .color(theme::text_primary()),
        );
        ui.add_space(4.0);
        egui::Frame::NONE
            .fill(theme::bg_panel_dark())
            .stroke(Stroke::new(1.0, theme::border_subtle()))
            .corner_radius(CornerRadius::same(3))
            .inner_margin(egui::Margin::symmetric(10, 8))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(format!("{}:", self.t(TextKey::TotalAppTime)))
                            .size(12.0)
                            .color(theme::text_muted()),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(format_duration(self.total_usage_secs()))
                                .monospace()
                                .strong()
                                .size(12.0)
                                .color(theme::accent()),
                        );
                    });
                });
                ui.add_space(2.0);
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(format!("{}:", self.t(TextKey::CurrentSessionTime)))
                            .size(11.5)
                            .color(theme::text_muted()),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(format_duration(self.session_elapsed_secs()))
                                .monospace()
                                .size(11.5)
                                .color(theme::text_primary()),
                        );
                    });
                });
            });
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_secs(1));

        ui.add_space(12.0);
        ui.separator();
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(self.t(TextKey::UpdatesTitle))
                    .strong()
                    .size(13.0)
                    .color(theme::text_primary()),
            );
            ui.label(
                egui::RichText::new(format!("(v{})", env!("CARGO_PKG_VERSION")))
                    .monospace()
                    .size(11.5)
                    .color(theme::text_muted()),
            );
        });
        ui.add_space(6.0);

        match self.updater.snapshot() {
            UpdateStatus::Idle => {
                if ui.button(self.t(TextKey::CheckUpdates)).clicked() {
                    self.updater.check_in_background(false);
                }
            }
            UpdateStatus::Checking => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(self.t(TextKey::CheckingUpdates));
                });
                ui.ctx().request_repaint();
            }
            UpdateStatus::UpToDate { version } => {
                ui.colored_label(
                    Color32::from_rgb(100, 200, 130),
                    format!("{} (v{version})", self.t(TextKey::UpToDate)),
                );
                ui.add_space(4.0);
                if ui.button(self.t(TextKey::CheckUpdates)).clicked() {
                    self.updater.check_in_background(false);
                }
            }
            UpdateStatus::Available {
                tag,
                notes,
                html_url,
                asset_url,
                asset_name,
            } => {
                ui.colored_label(
                    theme::accent(),
                    format!("{}: {tag}", self.t(TextKey::UpdateAvailable)),
                );
                if !notes.trim().is_empty() {
                    let preview: String = notes.lines().take(5).collect::<Vec<_>>().join("\n");
                    ui.label(
                        egui::RichText::new(preview)
                            .size(11.0)
                            .color(theme::text_muted()),
                    );
                }
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if let (Some(url), Some(name)) = (asset_url, asset_name)
                        && ui
                            .add(egui::Button::new(self.t(TextKey::DownloadInstall)).selected(true))
                            .clicked()
                    {
                        self.updater.download_update(tag.clone(), url, name);
                    }
                    if ui.button(self.t(TextKey::OpenRelease)).clicked() {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(html_url));
                    }
                });
            }
            UpdateStatus::Downloading { tag } => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(format!("{} ({tag})", self.t(TextKey::DownloadingUpdate)));
                });
                ui.ctx().request_repaint();
            }
            UpdateStatus::ReadyToRestart { tag, staged_exe } => {
                ui.colored_label(Color32::from_rgb(100, 200, 130), tag);
                if ui
                    .add(egui::Button::new(self.t(TextKey::RestartToUpdate)).selected(true))
                    .clicked()
                {
                    self.save_config();
                    match apply_staged_update_and_restart(&staged_exe) {
                        Ok(()) => {
                            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                        Err(err) => {
                            self.status_notice = Some((err, true));
                        }
                    }
                }
            }
            UpdateStatus::Error(err) => {
                ui.colored_label(Color32::from_rgb(235, 110, 110), err);
                ui.add_space(4.0);
                if ui.button(self.t(TextKey::CheckUpdates)).clicked() {
                    self.updater.check_in_background(false);
                }
            }
        }
    }

    fn render_appearance_tab(&mut self, ui: &mut egui::Ui) {
        let mut changed = false;

        ui.label(
            egui::RichText::new(self.t(TextKey::BaseThemeLabel))
                .strong()
                .size(12.5)
                .color(theme::text_primary()),
        );
        ui.add_space(6.0);

        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(6.0);
            for base in BaseTheme::ALL {
                let selected = self.theme_cfg.base == base;
                let preview = theme::ThemePalette::from_config(&ThemeConfig {
                    base,
                    accent_rgb: base.default_accent(),
                });
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(100.0, 50.0), Sense::click());
                let border = if selected {
                    theme::accent()
                } else if resp.hovered() {
                    theme::text_muted()
                } else {
                    theme::border_subtle()
                };
                ui.painter().rect(
                    rect,
                    3.0,
                    preview.bg_panel,
                    Stroke::new(if selected { 1.8 } else { 1.0 }, border),
                    egui::StrokeKind::Inside,
                );
                let top_bar = Rect::from_min_size(
                    rect.min + Vec2::new(4.0, 4.0),
                    Vec2::new(rect.width() - 8.0, 12.0),
                );
                ui.painter()
                    .rect_filled(top_bar, 2.0, preview.bg_panel_dark);
                ui.painter().circle_filled(
                    Pos2::new(top_bar.right() - 8.0, top_bar.center().y),
                    4.0,
                    preview.accent,
                );
                ui.painter().text(
                    Pos2::new(rect.center().x, rect.bottom() - 14.0),
                    egui::Align2::CENTER_CENTER,
                    self.t(base.label_key()),
                    egui::FontId::proportional(11.0),
                    preview.text_primary,
                );
                if resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if resp.clicked() {
                    if self.theme_cfg.accent_rgb == self.theme_cfg.base.default_accent() {
                        self.theme_cfg.accent_rgb = base.default_accent();
                    }
                    self.theme_cfg.base = base;
                    changed = true;
                }
            }
        });

        ui.add_space(12.0);
        ui.separator();
        ui.add_space(8.0);

        ui.label(
            egui::RichText::new(self.t(TextKey::AccentColorLabel))
                .strong()
                .size(12.5)
                .color(theme::text_primary()),
        );
        ui.add_space(6.0);

        ui.horizontal(|ui| {
            changed |= ui
                .color_edit_button_srgb(&mut self.theme_cfg.accent_rgb)
                .changed();
            let [r, g, b] = self.theme_cfg.accent_rgb;
            ui.label(
                egui::RichText::new(format!("#{r:02X}{g:02X}{b:02X}"))
                    .monospace()
                    .size(12.0)
                    .color(theme::text_primary()),
            );
            ui.add_space(8.0);
            let presets: [[u8; 3]; 8] = [
                [61, 174, 233],
                [225, 118, 156],
                [168, 96, 224],
                [72, 186, 114],
                [242, 140, 56],
                [225, 68, 76],
                [242, 198, 60],
                [56, 212, 208],
            ];
            for rgb in presets {
                let active = self.theme_cfg.accent_rgb == rgb;
                let (r_rect, r_resp) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::click());
                ui.painter().rect(
                    r_rect,
                    3.0,
                    Color32::from_rgb(rgb[0], rgb[1], rgb[2]),
                    Stroke::new(
                        if active { 2.0 } else { 1.0 },
                        if active {
                            theme::text_primary()
                        } else {
                            theme::border_subtle()
                        },
                    ),
                    egui::StrokeKind::Inside,
                );
                if r_resp.clicked() {
                    self.theme_cfg.accent_rgb = rgb;
                    changed = true;
                }
            }
        });

        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let mut r = self.theme_cfg.accent_rgb[0];
            let mut g = self.theme_cfg.accent_rgb[1];
            let mut b = self.theme_cfg.accent_rgb[2];
            ui.label("R:");
            if ui
                .add(egui::DragValue::new(&mut r).range(0..=255))
                .changed()
            {
                self.theme_cfg.accent_rgb[0] = r;
                changed = true;
            }
            ui.label("G:");
            if ui
                .add(egui::DragValue::new(&mut g).range(0..=255))
                .changed()
            {
                self.theme_cfg.accent_rgb[1] = g;
                changed = true;
            }
            ui.label("B:");
            if ui
                .add(egui::DragValue::new(&mut b).range(0..=255))
                .changed()
            {
                self.theme_cfg.accent_rgb[2] = b;
                changed = true;
            }
        });

        ui.add_space(12.0);
        ui.separator();
        ui.add_space(6.0);

        ui.label(
            egui::RichText::new(self.t(TextKey::ThemePreviewLabel))
                .size(11.5)
                .color(theme::text_muted()),
        );
        ui.add_space(4.0);
        egui::Frame::NONE
            .fill(theme::bg_panel_dark())
            .stroke(Stroke::new(1.0, theme::border_subtle()))
            .corner_radius(CornerRadius::same(3))
            .inner_margin(egui::Margin::same(10))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let mut sample_pct = 72.0_f32;
                    theme::scrub_bar(
                        ui,
                        Vec2::new(150.0, 22.0),
                        self.t(TextKey::Opacity),
                        "72%",
                        &mut sample_pct,
                        0.0..=100.0,
                    );
                    let _ = ui.add(
                        egui::Button::new(
                            egui::RichText::new(self.t(TextKey::Apply))
                                .color(theme::text_on_accent()),
                        )
                        .fill(theme::accent())
                        .min_size(Vec2::new(64.0, 22.0)),
                    );
                });
            });

        ui.add_space(12.0);
        if ui.button(self.t(TextKey::ResetDefaults)).clicked() {
            self.theme_cfg = ThemeConfig::default();
            changed = true;
        }

        if changed {
            theme::apply_studio_theme(ui.ctx(), &self.theme_cfg);
            self.save_config();
        }
    }
}

fn format_duration(total_secs: u64) -> String {
    let days = total_secs / 86_400;
    let hours = (total_secs % 86_400) / 3_600;
    let mins = (total_secs % 3_600) / 60;
    let secs = total_secs % 60;
    if days > 0 {
        format!("{days}d {hours:02}h {mins:02}m {secs:02}s")
    } else if hours > 0 {
        format!("{hours}h {mins:02}m {secs:02}s")
    } else if mins > 0 {
        format!("{mins}m {secs:02}s")
    } else {
        format!("{secs}s")
    }
}
