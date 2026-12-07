//! Desktop UI shell for `lelesketch` powered by `eframe` (`egui` + `wgpu`).

use eframe::egui;
use lelesketch_core::{BrushMode, BrushSettings, Language, Project, Rgba, TextKey};

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1200.0, 780.0])
            .with_min_inner_size([800.0, 520.0])
            .with_title("lelesketch"),
        ..Default::default()
    };

    eframe::run_native(
        "lelesketch",
        options,
        Box::new(|_cc| Ok(Box::new(LelesketchApp::new()))),
    )
}

struct LelesketchApp {
    project: Project,
    brush: BrushSettings,
    language: Language,
    is_playing: bool,
    playback_accumulator: f32,
    canvas_texture: Option<egui::TextureHandle>,
    canvas_dirty: bool,
    last_stroke_pos: Option<egui::Pos2>,
    zoom: f32,
    pan: egui::Vec2,
}

impl LelesketchApp {
    fn new() -> Self {
        Self {
            project: Project::new(960, 540),
            brush: BrushSettings::default(),
            language: Language::En,
            is_playing: false,
            playback_accumulator: 0.0,
            canvas_texture: None,
            canvas_dirty: true,
            last_stroke_pos: None,
            zoom: 1.0,
            pan: egui::Vec2::ZERO,
        }
    }

    fn t(&self, key: TextKey) -> &'static str {
        self.language.text(key)
    }

    fn advance_playback(&mut self, ctx: &egui::Context) {
        if !self.is_playing || self.project.frames.len() <= 1 {
            return;
        }
        let dt = ctx.input(|i| i.stable_dt).min(0.1);
        let frame_duration = 1.0 / self.project.fps.max(1.0);
        self.playback_accumulator += dt;
        while self.playback_accumulator >= frame_duration {
            self.playback_accumulator -= frame_duration;
            self.project.step_next_frame();
            self.canvas_dirty = true;
        }
        ctx.request_repaint();
    }

    fn sync_texture(&mut self, ctx: &egui::Context) {
        if !self.canvas_dirty && self.canvas_texture.is_some() {
            return;
        }
        let composite = self.project.render_composite(!self.is_playing);
        let image = egui::ColorImage::from_rgba_unmultiplied(
            [composite.width() as usize, composite.height() as usize],
            composite.as_bytes(),
        );
        match &mut self.canvas_texture {
            Some(tex) => tex.set(image, egui::TextureOptions::LINEAR),
            None => {
                self.canvas_texture =
                    Some(ctx.load_texture("canvas_composite", image, egui::TextureOptions::LINEAR));
            }
        }
        self.canvas_dirty = false;
    }

    fn render_top_bar(&mut self, ui: &mut egui::Ui) {
        egui::Panel::top("top_bar").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.heading(self.t(TextKey::AppTitle));
                ui.separator();

                let play_label = if self.is_playing {
                    self.t(TextKey::Pause)
                } else {
                    self.t(TextKey::Play)
                };
                if ui.button(play_label).clicked() {
                    self.is_playing = !self.is_playing;
                    self.playback_accumulator = 0.0;
                    self.canvas_dirty = true;
                }

                ui.label(self.t(TextKey::Fps));
                ui.add(egui::Slider::new(&mut self.project.fps, 1.0..=30.0).fixed_decimals(0));

                let onion_label = self.t(TextKey::OnionSkin);
                if ui
                    .checkbox(&mut self.project.onion_skin.enabled, onion_label)
                    .changed()
                {
                    self.canvas_dirty = true;
                }

                if ui.button(self.t(TextKey::ResetView)).clicked() {
                    self.zoom = 1.0;
                    self.pan = egui::Vec2::ZERO;
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(self.language.code()).clicked() {
                        self.language = self.language.toggle();
                    }
                    ui.label(self.t(TextKey::Language));
                });
            });
        });
    }

    fn render_tool_panel(&mut self, ui: &mut egui::Ui) {
        egui::Panel::left("tools_panel")
            .default_size(210.0)
            .resizable(false)
            .show(ui, |ui| {
                ui.heading(self.t(TextKey::Tools));
                ui.separator();

                ui.horizontal(|ui| {
                    if ui
                        .selectable_label(
                            self.brush.mode == BrushMode::Brush,
                            self.t(TextKey::Brush),
                        )
                        .clicked()
                    {
                        self.brush.mode = BrushMode::Brush;
                    }
                    if ui
                        .selectable_label(
                            self.brush.mode == BrushMode::Eraser,
                            self.t(TextKey::Eraser),
                        )
                        .clicked()
                    {
                        self.brush.mode = BrushMode::Eraser;
                    }
                });

                ui.add_space(8.0);
                ui.label(self.t(TextKey::BrushSize));
                ui.add(egui::Slider::new(&mut self.brush.size, 1.0..=64.0).fixed_decimals(0));

                ui.label(self.t(TextKey::Opacity));
                ui.add(egui::Slider::new(&mut self.brush.opacity, 0.05..=1.0).fixed_decimals(2));

                ui.add_space(8.0);
                ui.label(self.t(TextKey::Color));
                let mut color_srgba = [
                    self.brush.color.r,
                    self.brush.color.g,
                    self.brush.color.b,
                    self.brush.color.a,
                ];
                if ui
                    .color_edit_button_srgba_unmultiplied(&mut color_srgba)
                    .changed()
                {
                    self.brush.color = Rgba::new(
                        color_srgba[0],
                        color_srgba[1],
                        color_srgba[2],
                        color_srgba[3],
                    );
                }

                ui.horizontal_wrapped(|ui| {
                    let palette = [
                        Rgba::new(24, 24, 28, 255),
                        Rgba::new(220, 68, 76, 255),
                        Rgba::new(56, 132, 232, 255),
                        Rgba::new(58, 178, 108, 255),
                        Rgba::new(242, 184, 48, 255),
                        Rgba::new(164, 96, 224, 255),
                    ];
                    for swatch in palette {
                        let c = egui::Color32::from_rgba_unmultiplied(
                            swatch.r, swatch.g, swatch.b, swatch.a,
                        );
                        let (rect, response) =
                            ui.allocate_exact_size(egui::vec2(22.0, 22.0), egui::Sense::click());
                        ui.painter().rect_filled(rect, 4.0, c);
                        if response.clicked() {
                            self.brush.color = swatch;
                            self.brush.mode = BrushMode::Brush;
                        }
                    }
                });

                ui.add_space(16.0);
                if ui.button(self.t(TextKey::ClearFrame)).clicked() {
                    self.project.clear_active_layer();
                    self.canvas_dirty = true;
                }
            });
    }

    fn render_timeline_panel(&mut self, ui: &mut egui::Ui) {
        egui::Panel::bottom("timeline_panel")
            .default_size(88.0)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.strong(self.t(TextKey::Timeline));
                    ui.separator();

                    if ui.button(self.t(TextKey::AddFrame)).clicked() {
                        self.is_playing = false;
                        self.project.add_frame_after_active();
                        self.canvas_dirty = true;
                    }
                    if ui.button(self.t(TextKey::DuplicateFrame)).clicked() {
                        self.is_playing = false;
                        self.project.duplicate_active_frame();
                        self.canvas_dirty = true;
                    }
                    let can_delete = self.project.frames.len() > 1;
                    if ui
                        .add_enabled(can_delete, egui::Button::new(self.t(TextKey::DeleteFrame)))
                        .clicked()
                    {
                        self.is_playing = false;
                        self.project.delete_active_frame();
                        self.canvas_dirty = true;
                    }
                });

                ui.add_space(4.0);
                egui::ScrollArea::horizontal().show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let frame_word = self.t(TextKey::FrameLabel);
                        for idx in 0..self.project.frames.len() {
                            let selected = idx == self.project.active_frame;
                            let label = format!("{frame_word} {}", idx + 1);
                            if ui.selectable_label(selected, label).clicked() {
                                self.is_playing = false;
                                self.project.active_frame = idx;
                                self.canvas_dirty = true;
                            }
                        }
                    });
                });
            });
    }

    fn render_canvas_viewport(&mut self, ui: &mut egui::Ui) {
        egui::CentralPanel::default().show(ui, |ui| {
            let available = ui.available_size();
            let (viewport_rect, response) =
                ui.allocate_exact_size(available, egui::Sense::click_and_drag());
            ui.painter()
                .rect_filled(viewport_rect, 0.0, egui::Color32::from_rgb(38, 40, 46));

            if response.hovered() {
                let scroll_y = ui.input(|i| i.smooth_scroll_delta.y);
                if scroll_y.abs() > f32::EPSILON {
                    let factor = if scroll_y > 0.0 { 1.1 } else { 0.9 };
                    self.zoom = (self.zoom * factor).clamp(0.25, 8.0);
                }
            }

            if response.dragged_by(egui::PointerButton::Middle) {
                self.pan += response.drag_delta();
            }

            let canvas_w = self.project.width as f32;
            let canvas_h = self.project.height as f32;
            let base_scale = ((available.x - 32.0) / canvas_w)
                .min((available.y - 32.0) / canvas_h)
                .max(0.1);
            let scale = base_scale * self.zoom;
            let draw_size = egui::vec2(canvas_w * scale, canvas_h * scale);
            let canvas_rect =
                egui::Rect::from_center_size(viewport_rect.center() + self.pan, draw_size);

            if let Some(tex) = &self.canvas_texture {
                ui.painter().image(
                    tex.id(),
                    canvas_rect,
                    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    egui::Color32::WHITE,
                );
            }

            if !self.is_playing && response.dragged_by(egui::PointerButton::Primary) {
                if let Some(pointer_pos) = response.interact_pointer_pos() {
                    let canvas_pos = egui::pos2(
                        (pointer_pos.x - canvas_rect.min.x) / scale,
                        (pointer_pos.y - canvas_rect.min.y) / scale,
                    );
                    let prev = self.last_stroke_pos.unwrap_or(canvas_pos);
                    self.project.draw_stroke_segment(
                        prev.x,
                        prev.y,
                        canvas_pos.x,
                        canvas_pos.y,
                        &self.brush,
                    );
                    self.last_stroke_pos = Some(canvas_pos);
                    self.canvas_dirty = true;
                }
            } else if response.clicked() {
                if let Some(pointer_pos) = response.interact_pointer_pos() {
                    let canvas_pos = egui::pos2(
                        (pointer_pos.x - canvas_rect.min.x) / scale,
                        (pointer_pos.y - canvas_rect.min.y) / scale,
                    );
                    self.project.draw_stroke_segment(
                        canvas_pos.x,
                        canvas_pos.y,
                        canvas_pos.x,
                        canvas_pos.y,
                        &self.brush,
                    );
                    self.canvas_dirty = true;
                }
            } else {
                self.last_stroke_pos = None;
            }
        });
    }
}

impl eframe::App for LelesketchApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.advance_playback(&ctx);
        self.sync_texture(&ctx);

        self.render_top_bar(ui);
        self.render_tool_panel(ui);
        self.render_timeline_panel(ui);
        self.render_canvas_viewport(ui);
    }
}
