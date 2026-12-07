//! File menu, New Project dialog, `.lele` save/open, image/audio import, and PNG/GIF/MP4/WAV export.

use std::path::PathBuf;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Stroke, Vec2};
use lelesketch_core::{
    ExportOptions, Project, Rgba, TextKey, decode_image_bytes, export_gif_to_file,
    export_png_sequence, export_png_to_file, load_project_from_file, save_project_to_file,
};

use crate::LelesketchApp;
use crate::audio_player::decode_audio_file;
use crate::theme::{
    ACCENT_BLUE, ACCENT_ROW, BG_PANEL, BG_PANEL_DARK, BG_WIDGET, BORDER_SUBTLE, TEXT_MUTED,
    TEXT_PRIMARY,
};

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
    pub(crate) preset_category: usize,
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
            preset_category: 0,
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
                self.new_project_open = true;
                ui.close();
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
                self.commit_floating_transform();
                self.clear_selection();
                self.history.clear();
                self.stop_audio_playback();
                self.is_playing = false;
                if loaded.audio.is_some() {
                    self.sound_panel_open = true;
                }
                self.project = loaded;
                self.current_project_path = Some(path.to_path_buf());
                self.invalidate_full_canvas();
                self.status_notice = None;
            }
            Err(err) => {
                self.status_notice = Some((err, true));
            }
        }
    }

    pub(crate) fn save_project_dialog(&mut self, force_save_as: bool) {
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
            return;
        };
        match save_project_to_file(&self.project, &path) {
            Ok(()) => {
                self.current_project_path = Some(path);
                self.status_notice = None;
            }
            Err(err) => {
                self.status_notice = Some((err, true));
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
                self.project.add_image_layer(name, &buf);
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
        let cat_labels = [
            self.t(TextKey::CategoryVideo),
            self.t(TextKey::CategorySocial),
            self.t(TextKey::CategoryPixel),
        ];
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
        let lbl_preview = self.t(TextKey::PreviewLabel);
        let lbl_landscape = self.t(TextKey::LandscapeLabel);
        let lbl_portrait = self.t(TextKey::PortraitLabel);
        let lbl_square = self.t(TextKey::SquareLabel);
        let lbl_create = self.t(TextKey::Create);
        let lbl_cancel = self.t(TextKey::Cancel);

        let mut trigger_create = false;
        let mut trigger_cancel = false;

        egui::Window::new(title)
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_size(Vec2::new(560.0, 380.0))
            .frame(
                egui::Frame::NONE
                    .fill(BG_PANEL)
                    .stroke(Stroke::new(1.0, BORDER_SUBTLE))
                    .corner_radius(CornerRadius::same(3))
                    .inner_margin(egui::Margin::same(14)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(340.0);

                        // Category tabs + preset grid
                        ui.label(
                            egui::RichText::new(lbl_presets)
                                .size(11.0)
                                .color(TEXT_MUTED),
                        );
                        ui.add_space(2.0);
                        ui.horizontal(|ui| {
                            for (idx, cat) in cat_labels.iter().enumerate() {
                                let selected = self.new_project_draft.preset_category == idx;
                                if ui.selectable_label(selected, *cat).clicked() {
                                    self.new_project_draft.preset_category = idx;
                                }
                            }
                        });
                        ui.add_space(4.0);

                        let presets: &[(&str, u32, u32, Option<f32>)] =
                            match self.new_project_draft.preset_category {
                                0 => &[
                                    ("Sketch 16:9", 960, 540, Some(12.0)),
                                    ("HD 720p", 1280, 720, Some(24.0)),
                                    ("Full HD 1080p", 1920, 1080, Some(24.0)),
                                    ("2K QHD", 2560, 1440, Some(24.0)),
                                    ("4K UHD", 3840, 2160, Some(24.0)),
                                    ("4:3 Classic", 1440, 1080, Some(12.0)),
                                ],
                                1 => &[
                                    ("Shorts / Reels 9:16", 1080, 1920, Some(30.0)),
                                    ("Vertical HD 9:16", 720, 1280, Some(24.0)),
                                    ("Portrait 4:5", 1080, 1350, Some(24.0)),
                                    ("Square 1:1", 1080, 1080, Some(24.0)),
                                ],
                                _ => &[
                                    ("Sprite 64×64", 64, 64, Some(12.0)),
                                    ("Sprite 128×128", 128, 128, Some(12.0)),
                                    ("Canvas 256×256", 256, 256, Some(12.0)),
                                    ("Pixel 16:9", 320, 180, Some(12.0)),
                                ],
                            };

                        egui::Frame::NONE
                            .fill(BG_PANEL_DARK)
                            .stroke(Stroke::new(1.0, BORDER_SUBTLE))
                            .corner_radius(CornerRadius::same(2))
                            .inner_margin(egui::Margin::same(6))
                            .show(ui, |ui| {
                                ui.horizontal_wrapped(|ui| {
                                    for &(name, w, h, rec_fps) in presets {
                                        let active = self.new_project_draft.width == w
                                            && self.new_project_draft.height == h;
                                        let label = format!("{name}\n{w}×{h}");
                                        let btn = egui::Button::new(
                                            egui::RichText::new(label).size(10.5),
                                        )
                                        .fill(if active { ACCENT_ROW } else { BG_WIDGET })
                                        .stroke(Stroke::new(
                                            1.0,
                                            if active { ACCENT_BLUE } else { BORDER_SUBTLE },
                                        ))
                                        .min_size(Vec2::new(102.0, 34.0));
                                        if ui.add(btn).clicked() {
                                            self.new_project_draft.apply_preset(w, h);
                                            if let Some(fps) = rec_fps {
                                                self.new_project_draft.fps = fps;
                                            }
                                        }
                                    }
                                });
                            });

                        ui.add_space(10.0);

                        // Dimensions + Aspect Ratio Lock + Quick Ratio Pills
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new(lbl_width).size(11.5).color(TEXT_MUTED));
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

                            ui.label(egui::RichText::new("×").color(TEXT_MUTED));

                            ui.label(egui::RichText::new(lbl_height).size(11.5).color(TEXT_MUTED));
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

                        ui.add_space(5.0);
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
                        });

                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new(lbl_fps).size(11.5).color(TEXT_MUTED));
                            ui.add(
                                egui::DragValue::new(&mut self.new_project_draft.fps)
                                    .range(1.0..=60.0),
                            );
                            for fps_opt in [8.0_f32, 12.0, 24.0, 30.0, 60.0] {
                                let sel = (self.new_project_draft.fps - fps_opt).abs() < 0.1;
                                if ui.selectable_label(sel, format!("{fps_opt:.0}")).clicked() {
                                    self.new_project_draft.fps = fps_opt;
                                }
                            }
                        });

                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new(lbl_bg).size(11.5).color(TEXT_MUTED));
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
                    });

                    ui.add_space(10.0);
                    paint_canvas_preview_card(
                        ui,
                        &self.new_project_draft,
                        lbl_preview,
                        (lbl_landscape, lbl_portrait, lbl_square),
                    );
                });

                ui.add_space(12.0);
                ui.separator();
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui
                        .add(
                            egui::Button::new(lbl_create)
                                .selected(true)
                                .min_size(Vec2::new(88.0, 26.0)),
                        )
                        .clicked()
                    {
                        trigger_create = true;
                    }
                    if ui
                        .add(egui::Button::new(lbl_cancel).min_size(Vec2::new(78.0, 26.0)))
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
        self.commit_floating_transform();
        self.clear_selection();
        self.history.clear();
        self.stop_audio_playback();
        self.is_playing = false;

        let mut project = Project::new(
            self.new_project_draft.width.clamp(16, 4096),
            self.new_project_draft.height.clamp(16, 4096),
        );
        project.fps = self.new_project_draft.fps.clamp(1.0, 60.0);
        project.background = self.new_project_draft.background_rgba();
        if let Some(first) = project.layers.first_mut() {
            first.name = format!("{} 1", self.language.text(TextKey::LayerDefaultName));
        }
        self.project = project;
        self.current_project_path = None;
        self.zoom = 1.0;
        self.pan = Vec2::ZERO;
        self.last_tex_nearest = false;
        self.invalidate_full_canvas();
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
                    .fill(BG_PANEL)
                    .stroke(Stroke::new(1.0, BORDER_SUBTLE))
                    .corner_radius(CornerRadius::same(3))
                    .inner_margin(egui::Margin::same(12)),
            )
            .show(ctx, |ui| {
                ui.label(
                    egui::RichText::new(self.t(TextKey::ExportFormat))
                        .size(11.0)
                        .color(TEXT_MUTED),
                );
                egui::Frame::NONE
                    .fill(BG_PANEL_DARK)
                    .stroke(Stroke::new(1.0, BORDER_SUBTLE))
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
                            .color(TEXT_PRIMARY),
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

fn paint_canvas_preview_card(
    ui: &mut egui::Ui,
    draft: &NewProjectDraft,
    header_label: &str,
    orientations: (&str, &str, &str),
) {
    let (landscape, portrait, square) = orientations;
    egui::Frame::NONE
        .fill(BG_PANEL_DARK)
        .stroke(Stroke::new(1.0, BORDER_SUBTLE))
        .corner_radius(CornerRadius::same(2))
        .inner_margin(egui::Margin::same(10))
        .show(ui, |ui| {
            ui.set_width(184.0);
            ui.label(
                egui::RichText::new(header_label)
                    .size(11.0)
                    .color(TEXT_MUTED),
            );
            ui.add_space(6.0);

            let (box_rect, _) =
                ui.allocate_exact_size(Vec2::new(180.0, 140.0), egui::Sense::hover());
            let painter = ui.painter();
            painter.rect_filled(box_rect, 2.0, Color32::from_rgb(20, 22, 26));

            let w = draft.width.max(1) as f32;
            let h = draft.height.max(1) as f32;
            let max_span = 122.0;
            let scale = (max_span / w).min(max_span / h);
            let canvas_rect = Rect::from_center_size(
                box_rect.center(),
                Vec2::new((w * scale).max(6.0), (h * scale).max(6.0)),
            );

            let bg = draft.background_rgba();
            if bg.a == 0 {
                // Draw crisp checkerboard inside transparent preview frame
                painter.rect_filled(canvas_rect, 0.0, Color32::from_rgb(205, 208, 214));
                let tile = 8.0;
                let cols = (canvas_rect.width() / tile).ceil() as i32;
                let rows = (canvas_rect.height() / tile).ceil() as i32;
                for r in 0..rows {
                    for c in 0..cols {
                        if (r + c) % 2 == 1 {
                            let tr = Rect::from_min_max(
                                Pos2::new(
                                    canvas_rect.left() + c as f32 * tile,
                                    canvas_rect.top() + r as f32 * tile,
                                ),
                                Pos2::new(
                                    (canvas_rect.left() + (c + 1) as f32 * tile)
                                        .min(canvas_rect.right()),
                                    (canvas_rect.top() + (r + 1) as f32 * tile)
                                        .min(canvas_rect.bottom()),
                                ),
                            );
                            painter.rect_filled(tr, 0.0, Color32::from_rgb(154, 158, 166));
                        }
                    }
                }
            } else {
                painter.rect_filled(
                    canvas_rect,
                    0.0,
                    Color32::from_rgba_unmultiplied(bg.r, bg.g, bg.b, bg.a),
                );
            }
            painter.rect_stroke(
                canvas_rect,
                0.0,
                Stroke::new(1.0, ACCENT_BLUE),
                egui::StrokeKind::Outside,
            );

            ui.add_space(6.0);
            let ratio_str = format_aspect_ratio(draft.width, draft.height);
            let orient = if draft.width > draft.height {
                landscape
            } else if draft.height > draft.width {
                portrait
            } else {
                square
            };
            let mb_per_cel =
                (f64::from(draft.width) * f64::from(draft.height) * 4.0) / (1024.0 * 1024.0);

            ui.label(
                egui::RichText::new(format!("{} × {} px", draft.width, draft.height))
                    .strong()
                    .monospace()
                    .size(12.0)
                    .color(TEXT_PRIMARY),
            );
            ui.label(
                egui::RichText::new(format!("{ratio_str}  ·  {orient}"))
                    .size(11.0)
                    .color(ACCENT_BLUE),
            );
            ui.label(
                egui::RichText::new(format!("{mb_per_cel:.2} MB / cel · {:.0} fps", draft.fps))
                    .monospace()
                    .size(10.5)
                    .color(TEXT_MUTED),
            );
        });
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
