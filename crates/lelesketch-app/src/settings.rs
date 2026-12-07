//! Settings window with General preferences and configurable Shortcuts editor.

use eframe::egui::{self, Color32, CornerRadius, Key, Stroke, Vec2};
use lelesketch_core::{Language, TextKey};

use crate::LelesketchApp;
use crate::shortcuts::{AppAction, KeyBinding, ShortcutMap, default_palette};
use crate::theme::{
    ACCENT_BLUE, ACCENT_ROW, BG_PANEL, BG_PANEL_DARK, BG_WIDGET, BORDER_SUBTLE, TEXT_MUTED,
    TEXT_PRIMARY,
};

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
    }
}
