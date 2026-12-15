//! File menu, New Project dialog, `.lele` save/open, image/audio import, and PNG/GIF/MP4/WAV export.

use std::path::PathBuf;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use eframe::egui::{self, Color32, CornerRadius, Stroke, Vec2};
use lelesketch_core::{
    ExportOptions, Project, Rgba, TextKey, decode_image_bytes, export_gif_to_file,
    export_png_sequence, export_png_to_file, load_project_from_file, save_project_to_file,
};

use crate::LelesketchApp;
use crate::audio_player::decode_audio_file;
use crate::theme;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum ExportFormat {
    Png,
    PngSequence,
    #[default]
    Gif,
    Mp4,
    Wav,
}

impl ExportFormat {
    pub(crate) const ALL: [Self; 5] = [
        Self::Png,
        Self::PngSequence,
        Self::Gif,
        Self::Mp4,
        Self::Wav,
    ];

    pub(crate) const fn label_key(self) -> TextKey {
        match self {
            Self::Png => TextKey::FormatPng,
            Self::PngSequence => TextKey::FormatPngSeq,
            Self::Gif => TextKey::FormatGif,
            Self::Mp4 => TextKey::FormatMp4,
            Self::Wav => TextKey::FormatWav,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum NewProjectBg {
    #[default]
    White,
    Dark,
    Transparent,
    Custom,
}

#[derive(Debug, Clone)]
pub(crate) struct NewProjectDraft {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) fps: f32,
    pub(crate) bg_mode: NewProjectBg,
    pub(crate) custom_bg: Rgba,
    pub(crate) aspect_locked: bool,
    pub(crate) aspect_ratio: f64,
}

impl Default for NewProjectDraft {
    fn default() -> Self {
        Self {
            width: 960,
            height: 540,
            fps: 12.0,
            bg_mode: NewProjectBg::White,
            custom_bg: Rgba::new(238, 242, 248, 255),
            aspect_locked: true,
            aspect_ratio: 16.0 / 9.0,
        }
    }
}

impl NewProjectDraft {
    pub(crate) fn apply_preset(&mut self, width: u32, height: u32) {
        self.width = width.clamp(16, 4096);
        self.height = height.clamp(16, 4096);
        self.aspect_ratio = f64::from(self.width) / f64::from(self.height);
    }

    pub(crate) fn set_width(&mut self, next_w: u32) {
        let clamped_w = next_w.clamp(16, 4096);
        self.width = clamped_w;
        if self.aspect_locked {
            let ratio = self.aspect_ratio.max(0.05);
            self.height = (f64::from(clamped_w) / ratio).round().clamp(16.0, 4096.0) as u32;
        } else {
            self.aspect_ratio = f64::from(self.width) / f64::from(self.height);
        }
    }

    pub(crate) fn set_height(&mut self, next_h: u32) {
        let clamped_h = next_h.clamp(16, 4096);
        self.height = clamped_h;
        if self.aspect_locked {
            let ratio = self.aspect_ratio.max(0.05);
            self.width = (f64::from(clamped_h) * ratio).round().clamp(16.0, 4096.0) as u32;
        } else {
            self.aspect_ratio = f64::from(self.width) / f64::from(self.height);
        }
    }

    pub(crate) fn lock_to_ratio(&mut self, rw: u32, rh: u32) {
        let ratio = f64::from(rw) / f64::from(rh.max(1));
        self.aspect_locked = true;
        self.aspect_ratio = ratio;
        self.height = (f64::from(self.width) / ratio).round().clamp(16.0, 4096.0) as u32;
        // Re-snap width if height hit the 4096/16 clamp.
        self.width = (f64::from(self.height) * ratio).round().clamp(16.0, 4096.0) as u32;
    }

    pub(crate) fn swap_dimensions(&mut self) {
        std::mem::swap(&mut self.width, &mut self.height);
        self.aspect_ratio = f64::from(self.width) / f64::from(self.height.max(1));
    }

    #[must_use]
    pub(crate) fn background_rgba(&self) -> Rgba {
        match self.bg_mode {
            NewProjectBg::White => Rgba::WHITE,
            NewProjectBg::Dark => Rgba::new(26, 29, 36, 255),
            NewProjectBg::Transparent => Rgba::TRANSPARENT,
            NewProjectBg::Custom => self.custom_bg,
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct ExportDialogState {
    pub(crate) open: bool,
    pub(crate) format: ExportFormat,
    pub(crate) options: ExportOptions,
    pub(crate) include_audio: bool,
    pub(crate) ffmpeg_available: bool,
}

impl ExportDialogState {
    pub(crate) fn new() -> Self {
        Self {
            open: false,
            format: ExportFormat::Gif,
            options: ExportOptions::default(),
            include_audio: true,
            ffmpeg_available: is_ffmpeg_available(),
        }
    }
}

pub(crate) fn is_ffmpeg_available() -> bool {
    Command::new("ffmpeg")
        .arg("-version")
        .output()
        .is_ok_and(|out| out.status.success())
}

impl LelesketchApp {
    pub(crate) fn render_file_menu(&mut self, ui: &mut egui::Ui) {
        ui.menu_button(self.t(TextKey::FileMenu), |ui| {
            if ui.button(self.t(TextKey::NewProject)).clicked() {
                ui.close();
                self.new_project_open = true;
            }
            if ui.button(self.t(TextKey::OpenProject)).clicked() {
                ui.close();
                self.open_project_dialog();
            }
            if ui.button(self.t(TextKey::SaveProject)).clicked() {
                ui.close();
                self.save_project_dialog(false);
            }
            if ui.button(self.t(TextKey::SaveProjectAs)).clicked() {
                ui.close();
                self.save_project_dialog(true);
            }
            ui.separator();
            if ui.button(self.t(TextKey::ImportImage)).clicked() {
                ui.close();
                self.import_image_dialog();
            }
            if ui.button(self.t(TextKey::ImportAudio)).clicked() {
                ui.close();
                self.import_audio_dialog();
            }
            ui.separator();
            if ui.button(self.t(TextKey::ExportMenu)).clicked() {
                self.export_dialog.ffmpeg_available = is_ffmpeg_available();
                self.export_dialog.open = true;
                ui.close();
            }
        });
    }

    pub(crate) fn open_project_dialog(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("lelesketch project", &["lele"])
            .pick_file()
        else {
            return;
        };
        self.load_project_from_path(&path);
    }

    pub(crate) fn load_project_from_path(&mut self, path: &std::path::Path) {
        match load_project_from_file(path) {
            Ok(loaded) => {
                if self.is_current_tab_clean_untitled() {
                    self.replace_active_tab_with_project(loaded, Some(path.to_path_buf()), false);
                } else {
                    self.open_new_tab_with_project(loaded, Some(path.to_path_buf()), false);
                }
                self.status_notice = None;
            }
            Err(err) => {
                self.status_notice = Some((err, true));
            }
        }
    }

    pub(crate) fn save_project_dialog(&mut self, force_save_as: bool) -> bool {
        self.commit_floating_transform();
        let target_path = if !force_save_as && self.current_project_path.is_some() {
            self.current_project_path.clone()
        } else {
            rfd::FileDialog::new()
                .add_filter("lelesketch project", &["lele"])
                .set_file_name("animation.lele")
                .save_file()
        };
        let Some(path) = target_path else {
            return false;
        };
        match save_project_to_file(&self.project, &path) {
            Ok(()) => {
                self.current_project_path = Some(path);
                self.has_unsaved_changes = false;
                self.status_notice = None;
                true
            }
            Err(err) => {
                self.status_notice = Some((err, true));
                false
            }
        }
    }

    pub(crate) fn import_image_dialog(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Images", &["png", "jpg", "jpeg", "webp", "gif"])
            .pick_file()
        else {
            return;
        };
        self.load_image_from_path(&path);
    }

    pub(crate) fn load_image_from_path(&mut self, path: &std::path::Path) {
        let Ok(bytes) = std::fs::read(path) else {
            self.status_notice = Some(("Failed to read image file".to_owned(), true));
            return;
        };
        match decode_image_bytes(&bytes) {
            Ok(buf) => {
                self.commit_floating_transform();
                let name = path.file_stem().and_then(|s| s.to_str()).unwrap_or("Image");
                let entry = self.project.add_image_layer(name, &buf);
                self.push_history(entry);
                self.invalidate_full_canvas();
                self.status_notice = None;
            }
            Err(err) => {
                self.status_notice = Some((err, true));
            }
        }
    }

    pub(crate) fn import_audio_dialog(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Audio", &["wav", "mp3", "ogg", "flac"])
            .pick_file()
        else {
            return;
        };
        self.load_audio_from_path(&path);
    }

    pub(crate) fn load_audio_from_path(&mut self, path: &std::path::Path) {
        match decode_audio_file(path) {
            Ok(track) => {
                self.stop_audio_playback();
                self.project.audio = Some(track);
                self.sound_panel_open = true;
                self.mark_unsaved();
                self.status_notice = None;
            }
            Err(err) => {
                self.status_notice = Some((err, true));
            }
        }
    }

    pub(crate) fn render_new_project_modal(&mut self, ctx: &egui::Context) {
        if !self.new_project_open {
            return;
        }
        let mut open = self.new_project_open;
        let title = self.t(TextKey::NewProject).to_owned();
        let lbl_presets = self.t(TextKey::PresetsLabel);
        let lbl_width = self.t(TextKey::Width);
        let lbl_height = self.t(TextKey::Height);
        let lbl_lock = self.t(TextKey::LockAspect);
        let lbl_swap = self.t(TextKey::SwapOrientation);
        let lbl_free = self.t(TextKey::RatioFree);
        let lbl_fps = self.t(TextKey::Fps);
        let lbl_bg = self.t(TextKey::BackgroundLabel);
        let lbl_white = self.t(TextKey::WhiteBg);
        let lbl_dark = self.t(TextKey::DarkBg);
        let lbl_trans = self.t(TextKey::TransparentBg);
        let lbl_custom = self.t(TextKey::CustomBg);
        let lbl_create = self.t(TextKey::Create);
        let lbl_cancel = self.t(TextKey::Cancel);

        let mut trigger_create = false;
        let mut trigger_cancel = false;

        egui::Window::new(title)
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_size(Vec2::new(372.0, 260.0))
            .frame(
                egui::Frame::NONE
                    .fill(theme::bg_panel())
                    .stroke(Stroke::new(1.0, theme::border_subtle()))
                    .corner_radius(CornerRadius::same(3))
                    .inner_margin(egui::Margin::same(14)),
            )
            .show(ctx, |ui| {
                ui.set_width(356.0);
                ui.label(
                    egui::RichText::new(lbl_presets)
                        .size(11.0)
                        .color(theme::text_muted()),
                );
                ui.add_space(3.0);

                ui.horizontal_wrapped(|ui| {
                    for (label, w, h) in [
                        ("960×540", 960, 540),
                        ("1280×720", 1280, 720),
                        ("1920×1080", 1920, 1080),
                        ("1080×1920", 1080, 1920),
                        ("1080×1080", 1080, 1080),
                        ("64×64", 64, 64),
                        ("128×128", 128, 128),
                    ] {
                        let active =
                            self.new_project_draft.width == w && self.new_project_draft.height == h;
                        if ui.selectable_label(active, label).clicked() {
                            self.new_project_draft.apply_preset(w, h);
                        }
                    }
                });

                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(lbl_width)
                            .size(11.5)
                            .color(theme::text_muted()),
                    );
                    let mut w_val = self.new_project_draft.width;
                    if ui
                        .add(
                            egui::DragValue::new(&mut w_val)
                                .range(16..=4096)
                                .suffix(" px"),
                        )
                        .changed()
                    {
                        self.new_project_draft.set_width(w_val);
                    }

                    ui.label(egui::RichText::new("×").color(theme::text_muted()));

                    ui.label(
                        egui::RichText::new(lbl_height)
                            .size(11.5)
                            .color(theme::text_muted()),
                    );
                    let mut h_val = self.new_project_draft.height;
                    if ui
                        .add(
                            egui::DragValue::new(&mut h_val)
                                .range(16..=4096)
                                .suffix(" px"),
                        )
                        .changed()
                    {
                        self.new_project_draft.set_height(h_val);
                    }

                    if ui.button("⇄").on_hover_text(lbl_swap).clicked() {
                        self.new_project_draft.swap_dimensions();
                    }
                });

                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui
                        .toggle_value(&mut self.new_project_draft.aspect_locked, lbl_lock)
                        .changed()
                        && self.new_project_draft.aspect_locked
                    {
                        self.new_project_draft.aspect_ratio =
                            f64::from(self.new_project_draft.width)
                                / f64::from(self.new_project_draft.height.max(1));
                    }

                    if ui
                        .selectable_label(!self.new_project_draft.aspect_locked, lbl_free)
                        .clicked()
                    {
                        self.new_project_draft.aspect_locked = false;
                    }
                    for (label, rw, rh) in [
                        ("16:9", 16, 9),
                        ("9:16", 9, 16),
                        ("4:3", 4, 3),
                        ("1:1", 1, 1),
                    ] {
                        let target = f64::from(rw) / f64::from(rh);
                        let selected = self.new_project_draft.aspect_locked
                            && (self.new_project_draft.aspect_ratio - target).abs() < 0.005;
                        if ui.selectable_label(selected, label).clicked() {
                            self.new_project_draft.lock_to_ratio(rw, rh);
                        }
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let ratio_str = format_aspect_ratio(
                            self.new_project_draft.width,
                            self.new_project_draft.height,
                        );
                        ui.label(
                            egui::RichText::new(ratio_str)
                                .monospace()
                                .size(11.0)
                                .color(theme::accent()),
                        );
                    });
                });

                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(lbl_fps)
                            .size(11.5)
                            .color(theme::text_muted()),
                    );
                    ui.add(egui::DragValue::new(&mut self.new_project_draft.fps).range(1.0..=60.0));
                    for fps_opt in [12.0_f32, 24.0, 30.0, 60.0] {
                        let sel = (self.new_project_draft.fps - fps_opt).abs() < 0.1;
                        if ui.selectable_label(sel, format!("{fps_opt:.0}")).clicked() {
                            self.new_project_draft.fps = fps_opt;
                        }
                    }
                });

                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(lbl_bg)
                            .size(11.5)
                            .color(theme::text_muted()),
                    );
                    ui.radio_value(
                        &mut self.new_project_draft.bg_mode,
                        NewProjectBg::White,
                        lbl_white,
                    );
                    ui.radio_value(
                        &mut self.new_project_draft.bg_mode,
                        NewProjectBg::Dark,
                        lbl_dark,
                    );
                    ui.radio_value(
                        &mut self.new_project_draft.bg_mode,
                        NewProjectBg::Transparent,
                        lbl_trans,
                    );
                    ui.radio_value(
                        &mut self.new_project_draft.bg_mode,
                        NewProjectBg::Custom,
                        lbl_custom,
                    );
                    if self.new_project_draft.bg_mode == NewProjectBg::Custom {
                        let c = self.new_project_draft.custom_bg;
                        let mut c32 = Color32::from_rgba_unmultiplied(c.r, c.g, c.b, c.a);
                        if ui.color_edit_button_srgba(&mut c32).changed() {
                            let [r, g, b, a] = c32.to_srgba_unmultiplied();
                            self.new_project_draft.custom_bg = Rgba::new(r, g, b, a);
                        }
                    }
                });

                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if ui
                        .add(
                            egui::Button::new(lbl_create)
                                .selected(true)
                                .min_size(Vec2::new(82.0, 24.0)),
                        )
                        .clicked()
                    {
                        trigger_create = true;
                    }
                    if ui
                        .add(egui::Button::new(lbl_cancel).min_size(Vec2::new(76.0, 24.0)))
                        .clicked()
                    {
                        trigger_cancel = true;
                    }
                });
            });

        if trigger_create {
            self.create_new_project_from_draft();
            self.new_project_open = false;
        } else if trigger_cancel {
            self.new_project_open = false;
        } else {
            self.new_project_open &= open;
        }
    }

    fn create_new_project_from_draft(&mut self) {
        let mut project = Project::new(
            self.new_project_draft.width.clamp(16, 4096),
            self.new_project_draft.height.clamp(16, 4096),
        );
        project.fps = self.new_project_draft.fps.clamp(1.0, 60.0);
        project.background = self.new_project_draft.background_rgba();
        if let Some(first) = project.layers.first_mut() {
            first.name = format!("{} 1", self.language.text(TextKey::LayerDefaultName));
        }
        if self.is_current_tab_clean_untitled() {
            self.replace_active_tab_with_project(project, None, false);
        } else {
            self.open_new_tab_with_project(project, None, false);
        }
    }

    pub(crate) fn render_recovery_modal(&mut self, ctx: &egui::Context) {
        if !self.autosave.recovery_prompt_open {
            return;
        }
        let title = self.t(TextKey::RecoveryTitle).to_owned();
        let body = self.t(TextKey::RecoveryBody).to_owned();
        let lbl_restore = self.t(TextKey::RestoreSession).to_owned();
        let lbl_discard = self.t(TextKey::DiscardRecovery).to_owned();

        let mut choice: Option<bool> = None;
        egui::Window::new(title)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .collapsible(false)
            .resizable(false)
            .default_size(Vec2::new(380.0, 120.0))
            .frame(
                egui::Frame::NONE
                    .fill(theme::bg_panel())
                    .stroke(Stroke::new(1.0, theme::border_subtle()))
                    .corner_radius(CornerRadius::same(4))
                    .inner_margin(egui::Margin::same(14)),
            )
            .show(ctx, |ui| {
                ui.label(
                    egui::RichText::new(body)
                        .size(12.5)
                        .color(theme::text_primary()),
                );
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if ui
                        .add(
                            egui::Button::new(lbl_restore)
                                .fill(theme::accent())
                                .min_size(Vec2::new(0.0, 26.0)),
                        )
                        .clicked()
                    {
                        choice = Some(true);
                    }
                    if ui
                        .add(egui::Button::new(lbl_discard).min_size(Vec2::new(0.0, 26.0)))
                        .clicked()
                    {
                        choice = Some(false);
                    }
                });
            });

        match choice {
            Some(true) => match self.autosave.load_recovery() {
                Ok(loaded) => {
                    self.replace_active_tab_with_project(loaded, None, true);
                    self.status_notice = Some((self.t(TextKey::AutosaveNotice).to_owned(), false));
                }
                Err(err) => {
                    self.autosave.clear_recovery();
                    self.status_notice = Some((err, true));
                }
            },
            Some(false) => {
                self.autosave.clear_recovery();
            }
            None => {}
        }
    }

    pub(crate) fn render_unsaved_changes_modal(&mut self, ctx: &egui::Context) {
        if self.pending_discard_action.is_none() {
            return;
        }
        let title = self.t(TextKey::UnsavedChangesTitle).to_owned();
        let body = self.t(TextKey::UnsavedChangesBody).to_owned();
        let lbl_save = self.t(TextKey::SaveAndContinue).to_owned();
        let lbl_discard = self.t(TextKey::DiscardChanges).to_owned();
        let lbl_cancel = self.t(TextKey::Cancel).to_owned();

        let mut open = true;
        let mut choice: Option<u8> = None;

        egui::Window::new(title)
            .open(&mut open)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .collapsible(false)
            .resizable(false)
            .default_size(Vec2::new(360.0, 120.0))
            .frame(
                egui::Frame::NONE
                    .fill(theme::bg_panel())
                    .stroke(Stroke::new(1.0, theme::border_subtle()))
                    .corner_radius(CornerRadius::same(4))
                    .inner_margin(egui::Margin::same(14)),
            )
            .show(ctx, |ui| {
                ui.label(
                    egui::RichText::new(body)
                        .size(12.5)
                        .color(theme::text_primary()),
                );
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if ui
                        .add(
                            egui::Button::new(lbl_save)
                                .fill(theme::accent())
                                .min_size(Vec2::new(0.0, 26.0)),
                        )
                        .clicked()
                    {
                        choice = Some(1);
                    }
                    if ui
                        .add(egui::Button::new(lbl_discard).min_size(Vec2::new(0.0, 26.0)))
                        .clicked()
                    {
                        choice = Some(2);
                    }
                    if ui
                        .add(egui::Button::new(lbl_cancel).min_size(Vec2::new(0.0, 26.0)))
                        .clicked()
                    {
                        choice = Some(0);
                    }
                });
            });

        if !open || choice == Some(0) {
            self.pending_discard_action = None;
            return;
        }

        match choice {
            Some(1) => {
                if self.save_project_dialog(false)
                    && let Some(action) = self.pending_discard_action.take()
                {
                    self.execute_discard_action(ctx, action);
                }
            }
            Some(2) => {
                if let Some(action) = self.pending_discard_action.take() {
                    self.execute_discard_action(ctx, action);
                }
            }
            _ => {}
        }
    }

    pub(crate) fn render_export_modal(&mut self, ctx: &egui::Context) {
        if !self.export_dialog.open {
            return;
        }
        let mut open = self.export_dialog.open;
        let title = self.t(TextKey::ExportMenu).to_owned();
        egui::Window::new(title)
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_size(Vec2::new(380.0, 300.0))
            .frame(
                egui::Frame::NONE
                    .fill(theme::bg_panel())
                    .stroke(Stroke::new(1.0, theme::border_subtle()))
                    .corner_radius(CornerRadius::same(3))
                    .inner_margin(egui::Margin::same(12)),
            )
            .show(ctx, |ui| {
                ui.label(
                    egui::RichText::new(self.t(TextKey::ExportFormat))
                        .size(11.0)
                        .color(theme::text_muted()),
                );
                egui::Frame::NONE
                    .fill(theme::bg_panel_dark())
                    .stroke(Stroke::new(1.0, theme::border_subtle()))
                    .inner_margin(egui::Margin::same(8))
                    .show(ui, |ui| {
                        for fmt in ExportFormat::ALL {
                            let enabled = fmt != ExportFormat::Wav || self.project.audio.is_some();
                            let label = self.language.text(fmt.label_key());
                            ui.add_enabled(
                                enabled,
                                egui::RadioButton::new(self.export_dialog.format == fmt, label),
                            )
                            .clicked()
                            .then(|| self.export_dialog.format = fmt);
                        }
                    });

                ui.add_space(6.0);
                if self.export_dialog.format != ExportFormat::Wav {
                    ui.horizontal(|ui| {
                        ui.label(self.t(TextKey::ExportScale));
                        ui.add(
                            egui::DragValue::new(&mut self.export_dialog.options.scale)
                                .range(1..=8)
                                .suffix("×"),
                        );
                        ui.label(
                            egui::RichText::new(format!(
                                "{}×{}",
                                self.project.width * self.export_dialog.options.scale,
                                self.project.height * self.export_dialog.options.scale
                            ))
                            .monospace()
                            .size(11.0)
                            .color(theme::text_primary()),
                        );
                    });

                    let nearest_lbl = self.t(TextKey::NearestScale);
                    ui.checkbox(&mut self.export_dialog.options.nearest_scale, nearest_lbl);

                    if matches!(
                        self.export_dialog.format,
                        ExportFormat::Png | ExportFormat::PngSequence | ExportFormat::Gif
                    ) {
                        let trans_lbl = self.t(TextKey::TransparentBg);
                        ui.checkbox(&mut self.export_dialog.options.transparent_bg, trans_lbl);
                    }
                    if matches!(
                        self.export_dialog.format,
                        ExportFormat::PngSequence | ExportFormat::Mp4
                    ) {
                        let holds_lbl = self.t(TextKey::ExpandHolds);
                        ui.checkbox(&mut self.export_dialog.options.expand_holds, holds_lbl);
                    }
                }

                if self.export_dialog.format == ExportFormat::Mp4 {
                    if self.project.audio.is_some() {
                        let audio_lbl = self.t(TextKey::IncludeAudio);
                        ui.checkbox(&mut self.export_dialog.include_audio, audio_lbl);
                    }
                    if !self.export_dialog.ffmpeg_available {
                        ui.colored_label(
                            egui::Color32::from_rgb(242, 170, 76),
                            self.t(TextKey::FfmpegMissing),
                        );
                    }
                }

                ui.add_space(10.0);
                let can_export = self.export_dialog.format != ExportFormat::Mp4
                    || self.export_dialog.ffmpeg_available;
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(
                            can_export,
                            egui::Button::new(self.t(TextKey::ExportAction)).selected(true),
                        )
                        .clicked()
                    {
                        self.run_export();
                    }
                    if ui.button(self.t(TextKey::Cancel)).clicked() {
                        self.export_dialog.open = false;
                    }
                });
            });
        self.export_dialog.open &= open;
    }

    fn run_export(&mut self) {
        self.commit_floating_transform();
        let opts = self.export_dialog.options;
        let res = match self.export_dialog.format {
            ExportFormat::Png => {
                let Some(path) = rfd::FileDialog::new()
                    .add_filter("PNG", &["png"])
                    .set_file_name("frame.png")
                    .save_file()
                else {
                    return;
                };
                export_png_to_file(&self.project, self.project.active_frame, &path, &opts)
            }
            ExportFormat::PngSequence => {
                let Some(dir) = rfd::FileDialog::new().pick_folder() else {
                    return;
                };
                export_png_sequence(&self.project, &dir, "frame", &opts).map(|_| ())
            }
            ExportFormat::Gif => {
                let Some(path) = rfd::FileDialog::new()
                    .add_filter("GIF", &["gif"])
                    .set_file_name("animation.gif")
                    .save_file()
                else {
                    return;
                };
                export_gif_to_file(&self.project, &path, &opts)
            }
            ExportFormat::Wav => {
                let Some(audio) = &self.project.audio else {
                    return;
                };
                let Some(path) = rfd::FileDialog::new()
                    .add_filter("WAV", &["wav"])
                    .set_file_name("audio.wav")
                    .save_file()
                else {
                    return;
                };
                audio.export_wav_to_file(
                    &path,
                    self.project.total_duration_secs(),
                    self.project.fps,
                )
            }
            ExportFormat::Mp4 => {
                let Some(path) = rfd::FileDialog::new()
                    .add_filter("MP4 Video", &["mp4"])
                    .set_file_name("animation.mp4")
                    .save_file()
                else {
                    return;
                };
                export_mp4_via_ffmpeg(
                    &self.project,
                    &path,
                    &opts,
                    self.export_dialog.include_audio,
                )
            }
        };

        match res {
            Ok(()) => {
                self.export_dialog.open = false;
                self.status_notice = None;
            }
            Err(err) => {
                self.status_notice = Some((err, true));
            }
        }
    }
}

fn export_mp4_via_ffmpeg(
    project: &Project,
    output_path: &PathBuf,
    opts: &ExportOptions,
    include_audio: bool,
) -> Result<(), String> {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    let temp_dir = std::env::temp_dir().join(format!("lelesketch_mp4_{stamp}"));
    let mut seq_opts = *opts;
    seq_opts.transparent_bg = false;
    export_png_sequence(project, &temp_dir, "frame", &seq_opts)?;

    let mut cmd = Command::new("ffmpeg");
    cmd.arg("-y")
        .arg("-framerate")
        .arg(format!("{:.3}", project.fps.max(1.0)))
        .arg("-i")
        .arg(temp_dir.join("frame_%04d.png"));

    if include_audio && let Some(audio) = &project.audio {
        let wav_path = temp_dir.join("audio.wav");
        audio.export_wav_to_file(&wav_path, project.total_duration_secs(), project.fps)?;
        cmd.arg("-i").arg(wav_path);
    }

    // libx264 requires even pixel dimensions (pad 1px if odd).
    cmd.arg("-vf")
        .arg("pad=ceil(iw/2)*2:ceil(ih/2)*2")
        .arg("-c:v")
        .arg("libx264")
        .arg("-pix_fmt")
        .arg("yuv420p");

    if include_audio && project.audio.is_some() {
        cmd.arg("-c:a").arg("aac").arg("-shortest");
    }
    cmd.arg(output_path);

    let out = cmd
        .output()
        .map_err(|e| format!("Failed to spawn ffmpeg: {e}"))?;
    let _ = std::fs::remove_dir_all(&temp_dir);

    if out.status.success() {
        Ok(())
    } else {
        let stderr = String::from_utf8_lossy(&out.stderr);
        let tail = stderr.lines().last().unwrap_or("ffmpeg exited with error");
        Err(format!("FFmpeg error: {tail}"))
    }
}

fn format_aspect_ratio(w: u32, h: u32) -> String {
    let mut a = w.max(1);
    let mut b = h.max(1);
    while b != 0 {
        let t = b;
        b = a % b;
        a = t;
    }
    let rw = w.max(1) / a;
    let rh = h.max(1) / a;
    if rw <= 32 && rh <= 32 {
        format!("{rw}:{rh}")
    } else {
        format!("{:.2}:1", f64::from(w) / f64::from(h.max(1)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_project_aspect_lock_keeps_exact_16_9() {
        let mut draft = NewProjectDraft::default();
        draft.lock_to_ratio(16, 9);
        draft.set_width(1920);
        assert_eq!((draft.width, draft.height), (1920, 1080));
        draft.set_width(1280);
        assert_eq!((draft.width, draft.height), (1280, 720));
        draft.set_height(1440);
        assert_eq!((draft.width, draft.height), (2560, 1440));
        draft.swap_dimensions();
        assert_eq!((draft.width, draft.height), (1440, 2560));
        assert_eq!(format_aspect_ratio(1920, 1080), "16:9");
    }
}
