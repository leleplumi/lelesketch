//! Settings window with General preferences and configurable Shortcuts editor.

use eframe::egui::{self, Color32, CornerRadius, Key, Stroke, Vec2};
use lelesketch_core::{Language, TextKey};

use crate::LelesketchApp;
use crate::shortcuts::{AppAction, KeyBinding, ShortcutMap, default_palette};
use crate::theme::{
    ACCENT_BLUE, ACCENT_ROW, BG_PANEL, BG_PANEL_DARK, BG_WIDGET, BORDER_SUBTLE, TEXT_MUTED,
    TEXT_PRIMARY,
};
use crate::updater::{UpdateStatus, apply_staged_update_and_restart};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum SettingsTab {
    #[default]
    Shortcuts,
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
            .default_size(Vec2::new(500.0, 520.0))
            .frame(
                egui::Frame::NONE
                    .fill(BG_PANEL)
                    .stroke(Stroke::new(1.0, BORDER_SUBTLE))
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
            .fill(BG_PANEL_DARK)
            .stroke(Stroke::new(1.0, BORDER_SUBTLE))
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
                                .fill(if is_waiting { ACCENT_ROW } else { BG_WIDGET })
                                .stroke(Stroke::new(
                                    1.0,
                                    if is_waiting {
                                        ACCENT_BLUE
                                    } else {
                                        BORDER_SUBTLE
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
                                                .color(TEXT_PRIMARY),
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
                                                            TEXT_MUTED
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
                .color(TEXT_PRIMARY),
        );
        ui.add_space(4.0);
        egui::Frame::NONE
            .fill(BG_PANEL_DARK)
            .stroke(Stroke::new(1.0, BORDER_SUBTLE))
            .corner_radius(CornerRadius::same(3))
            .inner_margin(egui::Margin::symmetric(10, 8))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(format!("{}:", self.t(TextKey::TotalAppTime)))
                            .size(12.0)
                            .color(TEXT_MUTED),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(format_duration(self.total_usage_secs()))
                                .monospace()
                                .strong()
                                .size(12.0)
                                .color(ACCENT_BLUE),
                        );
                    });
                });
                ui.add_space(2.0);
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(format!("{}:", self.t(TextKey::CurrentSessionTime)))
                            .size(11.5)
                            .color(TEXT_MUTED),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(format_duration(self.session_elapsed_secs()))
                                .monospace()
                                .size(11.5)
                                .color(TEXT_PRIMARY),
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
                    .color(TEXT_PRIMARY),
            );
            ui.label(
                egui::RichText::new(format!("(v{})", env!("CARGO_PKG_VERSION")))
                    .monospace()
                    .size(11.5)
                    .color(TEXT_MUTED),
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
                    ACCENT_BLUE,
                    format!("{}: {tag}", self.t(TextKey::UpdateAvailable)),
                );
                if !notes.trim().is_empty() {
                    let preview: String = notes.lines().take(5).collect::<Vec<_>>().join("\n");
                    ui.label(egui::RichText::new(preview).size(11.0).color(TEXT_MUTED));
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
