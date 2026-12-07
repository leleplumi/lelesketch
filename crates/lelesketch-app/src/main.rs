//! Desktop UI shell for `lelesketch` powered by `eframe` (`egui` + `wgpu`).

use eframe::egui;
use lelesketch_core::{
    BrushMode, BrushSettings, CanvasBuffer, DirtyRect, Language, Project, Rgba, TextKey,
};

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
    underlay_cache: Option<CanvasBuffer>,
    composite_cache: Option<CanvasBuffer>,
    full_rebuild_needed: bool,
    pending_dirty: Option<DirtyRect>,
    patch_rgba: Vec<u8>,
    is_drawing: bool,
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
            underlay_cache: None,
            composite_cache: None,
            full_rebuild_needed: true,
            pending_dirty: None,
            patch_rgba: Vec::new(),
            is_drawing: false,
            last_stroke_pos: None,
            zoom: 1.0,
            pan: egui::Vec2::ZERO,
        }
    }

    fn t(&self, key: TextKey) -> &'static str {
        self.language.text(key)
    }

    fn invalidate_full_canvas(&mut self) {
        self.full_rebuild_needed = true;
        self.pending_dirty = None;
    }

    fn advance_playback(&mut self, ctx: &egui::Context) {
        if !self.is_playing || self.project.frames.len() <= 1 {
            return;
        }
        let dt = ctx.input(|i| i.stable_dt).min(0.1);
        let base_frame_secs = 1.0 / self.project.fps.max(1.0);
        let hold = self.project.frames[self.project.active_frame]
            .duration_frames
            .max(1) as f32;
        let frame_duration = base_frame_secs * hold;

        self.playback_accumulator += dt;
        if self.playback_accumulator >= frame_duration {
            self.playback_accumulator -= frame_duration;
            self.project.step_next_frame();
            self.invalidate_full_canvas();
        }
        ctx.request_repaint();
    }

    fn sync_texture(&mut self, ctx: &egui::Context) {
        if self.full_rebuild_needed || self.canvas_texture.is_none() {
            let underlay = self.project.render_underlay(!self.is_playing);
            let mut composite = underlay.clone();
            for layer in self.project.frames[self.project.active_frame]
                .layers
                .iter()
                .skip(self.project.active_layer)
            {
                if layer.visible {
                    composite.composite_over(&layer.buffer, 1.0, None);
                }
            }

            let image = egui::ColorImage::from_rgba_unmultiplied(
                [composite.width() as usize, composite.height() as usize],
                composite.as_bytes(),
            );
            match &mut self.canvas_texture {
                Some(tex) => tex.set(image, egui::TextureOptions::LINEAR),
                None => {
                    self.canvas_texture = Some(ctx.load_texture(
                        "canvas_composite",
                        image,
                        egui::TextureOptions::LINEAR,
                    ));
                }
            }
            self.underlay_cache = Some(underlay);
            self.composite_cache = Some(composite);
            self.full_rebuild_needed = false;
            self.pending_dirty = None;
            return;
        }

        if let Some(dirty) = self.pending_dirty.take() {
            if let (Some(underlay), Some(composite), Some(tex)) = (
                &self.underlay_cache,
                &mut self.composite_cache,
                &mut self.canvas_texture,
            ) {
                self.project.recomposite_region(underlay, composite, dirty);
                composite.write_region_rgba(dirty, &mut self.patch_rgba);
                let patch = egui::ColorImage::from_rgba_unmultiplied(
                    [dirty.width as usize, dirty.height as usize],
                    &self.patch_rgba,
                );
                tex.set_partial(
                    [dirty.x as usize, dirty.y as usize],
                    patch,
                    egui::TextureOptions::LINEAR,
                );
            } else {
                self.invalidate_full_canvas();
            }
        }
    }

    fn record_dirty(&mut self, rect: Option<DirtyRect>) {
        if let Some(rect) = rect {
            self.pending_dirty = Some(match self.pending_dirty {
                Some(prev) => prev.union(rect),
                None => rect,
            });
        }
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
                    self.is_drawing = false;
                    self.last_stroke_pos = None;
                    self.playback_accumulator = 0.0;
                    self.invalidate_full_canvas();
                }

                ui.label(self.t(TextKey::Fps));
                ui.add(egui::Slider::new(&mut self.project.fps, 1.0..=30.0).fixed_decimals(0));

                let onion_label = self.t(TextKey::OnionSkin);
                if ui
                    .checkbox(&mut self.project.onion_skin.enabled, onion_label)
                    .changed()
                {
                    self.invalidate_full_canvas();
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
                    self.invalidate_full_canvas();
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
                        self.invalidate_full_canvas();
                    }
                    if ui.button(self.t(TextKey::DuplicateFrame)).clicked() {
                        self.is_playing = false;
                        self.project.duplicate_active_frame();
                        self.invalidate_full_canvas();
                    }
                    let can_delete = self.project.frames.len() > 1;
                    if ui
                        .add_enabled(can_delete, egui::Button::new(self.t(TextKey::DeleteFrame)))
                        .clicked()
                    {
                        self.is_playing = false;
                        self.project.delete_active_frame();
                        self.invalidate_full_canvas();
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
                                self.invalidate_full_canvas();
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

            self.handle_stroke_input(ui, &response, canvas_rect, scale);

            if !self.is_playing
                && let Some(hover_pos) = response.hover_pos()
                && canvas_rect.contains(hover_pos)
            {
                let cursor_radius = (self.brush.size * 0.5 * scale).max(1.5);
                ui.painter().circle_stroke(
                    hover_pos,
                    cursor_radius,
                    egui::Stroke::new(1.0, egui::Color32::from_rgba_unmultiplied(40, 40, 48, 180)),
                );
            }
        });
    }

    fn handle_stroke_input(
        &mut self,
        ui: &egui::Ui,
        response: &egui::Response,
        canvas_rect: egui::Rect,
        scale: f32,
    ) {
        if self.is_playing {
            self.is_drawing = false;
            self.last_stroke_pos = None;
            return;
        }

        let to_canvas = |screen_pos: egui::Pos2| -> egui::Pos2 {
            egui::pos2(
                (screen_pos.x - canvas_rect.min.x) / scale,
                (screen_pos.y - canvas_rect.min.y) / scale,
            )
        };

        let (primary_down, samples, released) = ui.input(|i| {
            let down = i.pointer.primary_down();
            let mut released = i.pointer.primary_released();
            let mut points = Vec::new();
            for event in &i.raw.events {
                match event {
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        ..
                    } => {
                        points.push(*pos);
                    }
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed: false,
                        ..
                    } => {
                        points.push(*pos);
                        released = true;
                    }
                    egui::Event::PointerMoved(pos) => {
                        points.push(*pos);
                    }
                    _ => {}
                }
            }
            if points.is_empty()
                && let Some(pos) = i.pointer.interact_pos()
            {
                points.push(pos);
            }
            (down, points, released)
        });

        let pressed_inside = response.is_pointer_button_down_on()
            && primary_down
            && response
                .interact_pointer_pos()
                .is_some_and(|p| canvas_rect.contains(p));

        if !self.is_drawing && pressed_inside {
            self.is_drawing = true;
            self.last_stroke_pos = None;
        }

        if self.is_drawing {
            for screen_pos in samples {
                let canvas_pos = to_canvas(screen_pos);
                let prev = self.last_stroke_pos.unwrap_or(canvas_pos);
                let dirty = self.project.draw_stroke_segment(
                    prev.x,
                    prev.y,
                    canvas_pos.x,
                    canvas_pos.y,
                    &self.brush,
                );
                self.record_dirty(dirty);
                self.last_stroke_pos = Some(canvas_pos);
            }
        }

        if released || !primary_down {
            self.is_drawing = false;
            self.last_stroke_pos = None;
        }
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

        // Upload any dirty stroke regions immediately at the end of the frame
        // so the stroke appears on the same frame with zero one-frame delay.
        if self.pending_dirty.is_some() {
            self.sync_texture(&ctx);
        }
    }
}
