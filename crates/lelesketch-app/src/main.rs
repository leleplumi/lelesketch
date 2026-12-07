//! Desktop UI shell for `lelesketch` powered by `eframe` (`egui` + `wgpu`).

mod color_wheel;
mod icons;
mod theme;

use color_wheel::ColorWheelState;
use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Stroke, Vec2};
use icons::{IconKind, icon_button, paint_icon};
use lelesketch_core::{
    BrushMode, BrushPreset, BrushSettings, CanvasBuffer, DirtyRect, HistoryStack, Language,
    Project, Rgba, StrokeRecorder, TextKey,
};
use theme::{
    ACCENT_BLUE, ACCENT_BLUE_DIM, BG_CANVAS_SURROUND, BG_PANEL, BG_PANEL_DARK, BG_WIDGET,
    BORDER_SUBTLE, TEXT_MUTED, TEXT_PRIMARY, apply_studio_theme, docker_header,
};

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1360.0, 840.0])
            .with_min_inner_size([920.0, 600.0])
            .with_title("lelesketch"),
        ..Default::default()
    };

    eframe::run_native(
        "lelesketch",
        options,
        Box::new(|cc| {
            apply_studio_theme(&cc.egui_ctx);
            Ok(Box::new(LelesketchApp::new()))
        }),
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ActiveTool {
    Brush,
    Eraser,
    Bucket,
    Ruler,
    Eyedropper,
}

struct LelesketchApp {
    project: Project,
    tool: ActiveTool,
    active_preset: Option<BrushPreset>,
    brush: BrushSettings,
    fg_color: Rgba,
    bg_color: Rgba,
    bucket_tolerance: u8,
    color_wheel: ColorWheelState,
    language: Language,
    is_playing: bool,
    playback_accumulator: f32,
    history: HistoryStack,
    active_stroke: Option<StrokeRecorder>,
    ruler_anchor: Option<Pos2>,
    ruler_current: Option<Pos2>,
    canvas_texture: Option<egui::TextureHandle>,
    underlay_cache: Option<CanvasBuffer>,
    composite_cache: Option<CanvasBuffer>,
    full_rebuild_needed: bool,
    pending_dirty: Option<DirtyRect>,
    patch_rgba: Vec<u8>,
    is_drawing: bool,
    last_stroke_pos: Option<Pos2>,
    zoom: f32,
    pan: Vec2,
}

impl LelesketchApp {
    fn new() -> Self {
        let fg_color = Rgba::BLACK;
        let mut color_wheel = ColorWheelState::default();
        color_wheel.set_from_rgba(fg_color);
        let mut brush = BrushSettings::default();
        BrushPreset::InkPen.apply(&mut brush);
        brush.color = fg_color;

        Self {
            project: Project::new(960, 540),
            tool: ActiveTool::Brush,
            active_preset: Some(BrushPreset::InkPen),
            brush,
            fg_color,
            bg_color: Rgba::WHITE,
            bucket_tolerance: 24,
            color_wheel,
            language: Language::En,
            is_playing: false,
            playback_accumulator: 0.0,
            history: HistoryStack::new(64),
            active_stroke: None,
            ruler_anchor: None,
            ruler_current: None,
            canvas_texture: None,
            underlay_cache: None,
            composite_cache: None,
            full_rebuild_needed: true,
            pending_dirty: None,
            patch_rgba: Vec::new(),
            is_drawing: false,
            last_stroke_pos: None,
            zoom: 1.0,
            pan: Vec2::ZERO,
        }
    }

    fn t(&self, key: TextKey) -> &'static str {
        self.language.text(key)
    }

    fn invalidate_full_canvas(&mut self) {
        self.full_rebuild_needed = true;
        self.pending_dirty = None;
    }

    fn set_fg_color(&mut self, color: Rgba) {
        self.fg_color = color;
        self.brush.color = color;
        self.color_wheel.set_from_rgba(color);
    }

    fn swap_fg_bg(&mut self) {
        std::mem::swap(&mut self.fg_color, &mut self.bg_color);
        self.brush.color = self.fg_color;
        self.color_wheel.set_from_rgba(self.fg_color);
    }

    fn select_tool(&mut self, tool: ActiveTool) {
        self.tool = tool;
        self.is_drawing = false;
        self.last_stroke_pos = None;
        self.ruler_anchor = None;
        self.ruler_current = None;
        match tool {
            ActiveTool::Eraser => self.brush.mode = BrushMode::Eraser,
            ActiveTool::Brush | ActiveTool::Ruler => {
                self.brush.mode = BrushMode::Brush;
                self.brush.color = self.fg_color;
            }
            ActiveTool::Bucket | ActiveTool::Eyedropper => {}
        }
    }

    fn perform_undo(&mut self) {
        if let Some(delta) = self.history.pop_undo()
            && self.project.apply_delta(&delta, true)
        {
            self.is_playing = false;
            self.invalidate_full_canvas();
        }
    }

    fn perform_redo(&mut self) {
        if let Some(delta) = self.history.pop_redo()
            && self.project.apply_delta(&delta, false)
        {
            self.is_playing = false;
            self.invalidate_full_canvas();
        }
    }

    fn finish_active_stroke(&mut self) {
        if let Some(recorder) = self.active_stroke.take()
            && let Some(layer) = self
                .project
                .frames
                .get(recorder.frame_idx)
                .and_then(|f| f.layers.get(recorder.layer_idx))
            && let Some(delta) = recorder.finish(&layer.buffer)
        {
            self.history.push(delta);
        }
        self.is_drawing = false;
        self.last_stroke_pos = None;
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        ctx.input(|i| {
            let cmd = i.modifiers.ctrl || i.modifiers.mac_cmd;
            if cmd && i.key_pressed(egui::Key::Z) {
                if i.modifiers.shift {
                    self.perform_redo();
                } else {
                    self.perform_undo();
                }
            } else if cmd && i.key_pressed(egui::Key::Y) {
                self.perform_redo();
            } else if i.key_pressed(egui::Key::B) {
                self.select_tool(ActiveTool::Brush);
            } else if i.key_pressed(egui::Key::E) {
                self.select_tool(ActiveTool::Eraser);
            } else if i.key_pressed(egui::Key::G) {
                self.select_tool(ActiveTool::Bucket);
            } else if i.key_pressed(egui::Key::L) {
                self.select_tool(ActiveTool::Ruler);
            } else if i.key_pressed(egui::Key::I) {
                self.select_tool(ActiveTool::Eyedropper);
            } else if i.key_pressed(egui::Key::X) {
                self.swap_fg_bg();
            } else if i.key_pressed(egui::Key::Space) && !i.pointer.primary_down() {
                // Space+Drag pans; bare spacebar toggles play/pause only if not panning
            }
        });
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
                    composite.composite_over(&layer.buffer, layer.opacity, None);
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
            if let Some(rec) = &mut self.active_stroke {
                rec.record_dirty(Some(rect));
            }
        }
    }

    fn render_top_bar(&mut self, ui: &mut egui::Ui) {
        egui::Panel::top("top_bar")
            .frame(
                egui::Frame::NONE
                    .fill(BG_PANEL)
                    .inner_margin(egui::Margin::symmetric(8, 5))
                    .stroke(Stroke::new(1.0, BORDER_SUBTLE)),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.strong(self.t(TextKey::AppTitle));
                    ui.separator();

                    let undo_tip = format!("{} (Ctrl+Z)", self.t(TextKey::Undo));
                    if icon_button(
                        ui,
                        IconKind::Undo,
                        24.0,
                        false,
                        self.history.can_undo(),
                        &undo_tip,
                    )
                    .clicked()
                    {
                        self.perform_undo();
                    }

                    let redo_tip = format!("{} (Ctrl+Y)", self.t(TextKey::Redo));
                    if icon_button(
                        ui,
                        IconKind::Redo,
                        24.0,
                        false,
                        self.history.can_redo(),
                        &redo_tip,
                    )
                    .clicked()
                    {
                        self.perform_redo();
                    }

                    if ui.button(self.t(TextKey::ClearLayer)).clicked()
                        && let Some(delta) = self.project.clear_active_layer()
                    {
                        self.history.push(delta);
                        self.invalidate_full_canvas();
                    }

                    ui.separator();

                    match self.tool {
                        ActiveTool::Brush | ActiveTool::Eraser | ActiveTool::Ruler => {
                            let mut opacity_pct = self.brush.opacity * 100.0;
                            ui.label(self.t(TextKey::Opacity));
                            let op_slider = egui::Slider::new(&mut opacity_pct, 5.0..=100.0)
                                .fixed_decimals(0)
                                .suffix("%");
                            if ui.add_sized([125.0, 20.0], op_slider).changed() {
                                self.brush.opacity = (opacity_pct / 100.0).clamp(0.05, 1.0);
                            }

                            ui.separator();
                            ui.label(self.t(TextKey::BrushSize));
                            let size_slider = egui::Slider::new(&mut self.brush.size, 1.0..=96.0)
                                .fixed_decimals(0)
                                .suffix(" px");
                            ui.add_sized([130.0, 20.0], size_slider);

                            ui.separator();
                            let mut hard_pct = self.brush.hardness * 100.0;
                            ui.label(self.t(TextKey::Hardness));
                            let hard_slider = egui::Slider::new(&mut hard_pct, 0.0..=100.0)
                                .fixed_decimals(0)
                                .suffix("%");
                            if ui.add_sized([110.0, 20.0], hard_slider).changed() {
                                self.brush.hardness = (hard_pct / 100.0).clamp(0.0, 1.0);
                            }
                        }
                        ActiveTool::Bucket => {
                            let mut tol = f32::from(self.bucket_tolerance);
                            ui.label(self.t(TextKey::Tolerance));
                            if ui
                                .add_sized(
                                    [140.0, 20.0],
                                    egui::Slider::new(&mut tol, 0.0..=120.0).fixed_decimals(0),
                                )
                                .changed()
                            {
                                self.bucket_tolerance = tol.round().clamp(0.0, 255.0) as u8;
                            }
                        }
                        ActiveTool::Eyedropper => {
                            ui.label(self.t(TextKey::Eyedropper));
                        }
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button(self.language.code()).clicked() {
                            self.language = self.language.toggle();
                        }
                        ui.label(self.t(TextKey::Language));

                        ui.separator();
                        let fit_tip = self.t(TextKey::ResetView);
                        if icon_button(ui, IconKind::FitView, 24.0, false, true, fit_tip).clicked()
                        {
                            self.zoom = 1.0;
                            self.pan = Vec2::ZERO;
                        }

                        let onion_tip = self.t(TextKey::OnionSkin);
                        if icon_button(
                            ui,
                            IconKind::OnionSkin,
                            24.0,
                            self.project.onion_skin.enabled,
                            true,
                            onion_tip,
                        )
                        .clicked()
                        {
                            self.project.onion_skin.enabled = !self.project.onion_skin.enabled;
                            self.invalidate_full_canvas();
                        }
                    });
                });
            });
    }

    fn render_tool_dock(&mut self, ui: &mut egui::Ui) {
        egui::Panel::left("tool_dock")
            .default_size(48.0)
            .resizable(false)
            .frame(
                egui::Frame::NONE
                    .fill(BG_PANEL)
                    .inner_margin(egui::Margin::symmetric(6, 8))
                    .stroke(Stroke::new(1.0, BORDER_SUBTLE)),
            )
            .show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    let tools = [
                        (ActiveTool::Brush, IconKind::Brush, TextKey::Brush, "B"),
                        (ActiveTool::Eraser, IconKind::Eraser, TextKey::Eraser, "E"),
                        (ActiveTool::Bucket, IconKind::Bucket, TextKey::Bucket, "G"),
                        (ActiveTool::Ruler, IconKind::Ruler, TextKey::Ruler, "L"),
                        (
                            ActiveTool::Eyedropper,
                            IconKind::Eyedropper,
                            TextKey::Eyedropper,
                            "I",
                        ),
                    ];
                    for (tool, icon, label_key, key_hint) in tools {
                        let tip = format!("{} ({key_hint})", self.t(label_key));
                        if icon_button(ui, icon, 32.0, self.tool == tool, true, &tip).clicked() {
                            self.select_tool(tool);
                        }
                        ui.add_space(2.0);
                    }

                    ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
                        ui.add_space(4.0);
                        let swap_tip = format!("{} (X)", self.t(TextKey::SwapColors));
                        let (swatch_rect, swatch_resp) =
                            ui.allocate_exact_size(Vec2::splat(34.0), egui::Sense::click());
                        let bg_rect = Rect::from_min_size(
                            swatch_rect.min + Vec2::new(12.0, 12.0),
                            Vec2::splat(20.0),
                        );
                        let fg_rect = Rect::from_min_size(swatch_rect.min, Vec2::splat(22.0));
                        let bg_c = Color32::from_rgba_unmultiplied(
                            self.bg_color.r,
                            self.bg_color.g,
                            self.bg_color.b,
                            255,
                        );
                        let fg_c = Color32::from_rgba_unmultiplied(
                            self.fg_color.r,
                            self.fg_color.g,
                            self.fg_color.b,
                            255,
                        );
                        ui.painter().rect(
                            bg_rect,
                            2.0,
                            bg_c,
                            Stroke::new(1.0, BORDER_SUBTLE),
                            egui::StrokeKind::Outside,
                        );
                        ui.painter().rect(
                            fg_rect,
                            2.0,
                            fg_c,
                            Stroke::new(1.3, Color32::WHITE),
                            egui::StrokeKind::Outside,
                        );
                        if swatch_resp.on_hover_text(swap_tip).clicked() {
                            self.swap_fg_bg();
                        }
                    });
                });
            });
    }

    fn render_right_dock(&mut self, ui: &mut egui::Ui) {
        egui::Panel::right("right_dock")
            .default_size(258.0)
            .min_size(220.0)
            .max_size(340.0)
            .frame(
                egui::Frame::NONE
                    .fill(BG_PANEL)
                    .inner_margin(egui::Margin::symmetric(6, 6))
                    .stroke(Stroke::new(1.0, BORDER_SUBTLE)),
            )
            .show(ui, |ui| {
                // 1. Color Selector
                docker_header(ui, self.t(TextKey::ColorSelector));
                ui.vertical_centered(|ui| {
                    let mut color = self.fg_color;
                    if self.color_wheel.ui(ui, &mut color, 162.0) {
                        self.fg_color = color;
                        if self.tool == ActiveTool::Brush || self.tool == ActiveTool::Ruler {
                            self.brush.color = color;
                        }
                    }
                });
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    let swatches = [
                        Rgba::new(24, 24, 28, 255),
                        Rgba::new(255, 255, 255, 255),
                        Rgba::new(225, 68, 76, 255),
                        Rgba::new(242, 140, 56, 255),
                        Rgba::new(242, 198, 60, 255),
                        Rgba::new(72, 186, 114, 255),
                        Rgba::new(61, 174, 233, 255),
                        Rgba::new(152, 96, 224, 255),
                    ];
                    for swatch in swatches {
                        let c =
                            Color32::from_rgba_unmultiplied(swatch.r, swatch.g, swatch.b, swatch.a);
                        let (r, resp) =
                            ui.allocate_exact_size(Vec2::splat(20.0), egui::Sense::click());
                        ui.painter().rect(
                            r,
                            2.0,
                            c,
                            Stroke::new(1.0, BORDER_SUBTLE),
                            egui::StrokeKind::Inside,
                        );
                        if resp.clicked() {
                            self.set_fg_color(swatch);
                            if self.tool == ActiveTool::Eraser {
                                self.select_tool(ActiveTool::Brush);
                            }
                        }
                    }
                });

                ui.add_space(8.0);

                // 2. Layers
                docker_header(ui, self.t(TextKey::Layers));
                let mut layer_opacity_pct = self
                    .project
                    .active_layer_ref()
                    .map_or(100.0, |l| l.opacity * 100.0);
                ui.horizontal(|ui| {
                    ui.label(self.t(TextKey::Opacity));
                    let slider = egui::Slider::new(&mut layer_opacity_pct, 0.0..=100.0)
                        .fixed_decimals(0)
                        .suffix("%");
                    if ui.add_sized([155.0, 18.0], slider).changed()
                        && let Some(layer) = self.project.active_layer_mut()
                    {
                        layer.opacity = (layer_opacity_pct / 100.0).clamp(0.0, 1.0);
                        self.invalidate_full_canvas();
                    }
                });

                ui.add_space(4.0);
                let active_frame_idx = self.project.active_frame;
                let layer_count = self.project.frames[active_frame_idx].layers.len();
                let active_layer = self.project.active_layer;
                let mut new_active = None;
                let mut toggled_vis = false;

                egui::Frame::NONE
                    .fill(BG_PANEL_DARK)
                    .stroke(Stroke::new(1.0, BORDER_SUBTLE))
                    .corner_radius(CornerRadius::same(3))
                    .inner_margin(egui::Margin::same(4))
                    .show(ui, |ui| {
                        egui::ScrollArea::vertical()
                            .id_salt("layers_scroll")
                            .max_height(145.0)
                            .show(ui, |ui| {
                                let frame = &mut self.project.frames[active_frame_idx];
                                for idx in (0..layer_count).rev() {
                                    let layer = &mut frame.layers[idx];
                                    let is_selected = idx == active_layer;
                                    let row_fill = if is_selected {
                                        ACCENT_BLUE_DIM
                                    } else {
                                        BG_WIDGET
                                    };
                                    let row_stroke = if is_selected {
                                        Stroke::new(1.0, ACCENT_BLUE)
                                    } else {
                                        Stroke::NONE
                                    };
                                    egui::Frame::NONE
                                        .fill(row_fill)
                                        .stroke(row_stroke)
                                        .corner_radius(CornerRadius::same(2))
                                        .inner_margin(egui::Margin::symmetric(5, 3))
                                        .show(ui, |ui| {
                                            ui.horizontal(|ui| {
                                                let (eye_rect, eye_resp) = ui.allocate_exact_size(
                                                    Vec2::splat(16.0),
                                                    egui::Sense::click(),
                                                );
                                                let eye_icon = if layer.visible {
                                                    IconKind::EyeOpen
                                                } else {
                                                    IconKind::EyeClosed
                                                };
                                                paint_icon(
                                                    ui.painter(),
                                                    eye_rect.shrink(1.0),
                                                    eye_icon,
                                                    TEXT_PRIMARY,
                                                );
                                                if eye_resp.clicked() {
                                                    layer.visible = !layer.visible;
                                                    toggled_vis = true;
                                                }

                                                let text = format!(
                                                    "{} ({}%)",
                                                    layer.name,
                                                    (layer.opacity * 100.0).round() as u32
                                                );
                                                if ui
                                                    .add(
                                                        egui::Label::new(text)
                                                            .selectable(false)
                                                            .sense(egui::Sense::click()),
                                                    )
                                                    .clicked()
                                                {
                                                    new_active = Some(idx);
                                                }
                                            });
                                        });
                                    ui.add_space(2.0);
                                }
                            });
                    });

                if let Some(idx) = new_active {
                    self.project.active_layer = idx;
                    self.invalidate_full_canvas();
                } else if toggled_vis {
                    self.invalidate_full_canvas();
                }

                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let layer_prefix = self.t(TextKey::LayerDefaultName);
                    if icon_button(
                        ui,
                        IconKind::Plus,
                        24.0,
                        false,
                        true,
                        self.t(TextKey::AddLayer),
                    )
                    .clicked()
                    {
                        self.project.add_layer(layer_prefix);
                        self.invalidate_full_canvas();
                    }
                    if icon_button(
                        ui,
                        IconKind::Duplicate,
                        24.0,
                        false,
                        true,
                        self.t(TextKey::DuplicateLayer),
                    )
                    .clicked()
                    {
                        self.project.duplicate_active_layer();
                        self.invalidate_full_canvas();
                    }
                    if icon_button(
                        ui,
                        IconKind::ArrowUp,
                        24.0,
                        false,
                        self.project.active_layer + 1 < layer_count,
                        self.t(TextKey::MoveLayerUp),
                    )
                    .clicked()
                        && self.project.move_active_layer_up()
                    {
                        self.invalidate_full_canvas();
                    }
                    if icon_button(
                        ui,
                        IconKind::ArrowDown,
                        24.0,
                        false,
                        self.project.active_layer > 0,
                        self.t(TextKey::MoveLayerDown),
                    )
                    .clicked()
                        && self.project.move_active_layer_down()
                    {
                        self.invalidate_full_canvas();
                    }
                    if icon_button(
                        ui,
                        IconKind::Trash,
                        24.0,
                        false,
                        layer_count > 1,
                        self.t(TextKey::DeleteLayer),
                    )
                    .clicked()
                    {
                        self.project.delete_active_layer();
                        self.invalidate_full_canvas();
                    }
                });

                ui.add_space(8.0);

                // 3. Brush Presets
                docker_header(ui, self.t(TextKey::BrushPresets));
                let presets = [
                    (BrushPreset::Pencil, TextKey::PresetPencil),
                    (BrushPreset::InkPen, TextKey::PresetInk),
                    (BrushPreset::SoftAirbrush, TextKey::PresetSoft),
                    (BrushPreset::Marker, TextKey::PresetMarker),
                ];
                egui::Grid::new("brush_presets_grid")
                    .num_columns(2)
                    .spacing([6.0, 6.0])
                    .show(ui, |ui| {
                        for (idx, (preset, label_key)) in presets.iter().enumerate() {
                            let selected = self.active_preset == Some(*preset)
                                && self.tool == ActiveTool::Brush;
                            let btn = egui::Button::new(self.t(*label_key))
                                .selected(selected)
                                .min_size(Vec2::new(115.0, 26.0));
                            if ui.add(btn).clicked() {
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
            });
    }

    fn render_timeline_panel(&mut self, ui: &mut egui::Ui) {
        egui::Panel::bottom("timeline_dock")
            .default_size(108.0)
            .frame(
                egui::Frame::NONE
                    .fill(BG_PANEL)
                    .inner_margin(egui::Margin::symmetric(8, 6))
                    .stroke(Stroke::new(1.0, BORDER_SUBTLE)),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.strong(self.t(TextKey::Timeline));
                    ui.separator();

                    if icon_button(
                        ui,
                        IconKind::PrevFrame,
                        24.0,
                        false,
                        true,
                        self.t(TextKey::PrevFrame),
                    )
                    .clicked()
                    {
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
                    if icon_button(ui, play_icon, 24.0, self.is_playing, true, play_tip).clicked() {
                        self.is_playing = !self.is_playing;
                        self.is_drawing = false;
                        self.last_stroke_pos = None;
                        self.playback_accumulator = 0.0;
                        self.invalidate_full_canvas();
                    }

                    if icon_button(
                        ui,
                        IconKind::NextFrame,
                        24.0,
                        false,
                        true,
                        self.t(TextKey::NextFrame),
                    )
                    .clicked()
                    {
                        self.is_playing = false;
                        self.project.step_next_frame();
                        self.invalidate_full_canvas();
                    }

                    ui.separator();
                    ui.label(self.t(TextKey::Fps));
                    ui.add(
                        egui::DragValue::new(&mut self.project.fps)
                            .range(1.0..=60.0)
                            .speed(0.2)
                            .fixed_decimals(0),
                    );

                    ui.separator();
                    ui.label(self.t(TextKey::Hold));
                    let active_frame = &mut self.project.frames[self.project.active_frame];
                    ui.add(
                        egui::DragValue::new(&mut active_frame.duration_frames)
                            .range(1..=24)
                            .speed(0.1)
                            .suffix("x"),
                    );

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

                ui.add_space(6.0);
                egui::Frame::NONE
                    .fill(BG_PANEL_DARK)
                    .stroke(Stroke::new(1.0, BORDER_SUBTLE))
                    .corner_radius(CornerRadius::same(3))
                    .inner_margin(egui::Margin::same(4))
                    .show(ui, |ui| {
                        egui::ScrollArea::horizontal().show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let frame_word = self.t(TextKey::FrameLabel);
                                for idx in 0..self.project.frames.len() {
                                    let selected = idx == self.project.active_frame;
                                    let hold = self.project.frames[idx].duration_frames;
                                    let label = if hold > 1 {
                                        format!("{frame_word} {} (×{hold})", idx + 1)
                                    } else {
                                        format!("{frame_word} {}", idx + 1)
                                    };
                                    let btn = egui::Button::new(label)
                                        .selected(selected)
                                        .min_size(Vec2::new(76.0, 38.0));
                                    if ui.add(btn).clicked() {
                                        self.is_playing = false;
                                        self.project.active_frame = idx;
                                        self.project.active_layer = self
                                            .project
                                            .active_layer
                                            .min(self.project.frames[idx].layers.len() - 1);
                                        self.invalidate_full_canvas();
                                    }
                                }
                            });
                        });
                    });
            });
    }

    fn render_status_bar(&self, ui: &mut egui::Ui) {
        egui::Panel::bottom("status_bar")
            .default_size(22.0)
            .frame(
                egui::Frame::NONE
                    .fill(BG_PANEL_DARK)
                    .inner_margin(egui::Margin::symmetric(10, 3))
                    .stroke(Stroke::new(1.0, BORDER_SUBTLE)),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let tool_name = match self.tool {
                        ActiveTool::Brush => self.t(TextKey::Brush),
                        ActiveTool::Eraser => self.t(TextKey::Eraser),
                        ActiveTool::Bucket => self.t(TextKey::Bucket),
                        ActiveTool::Ruler => self.t(TextKey::Ruler),
                        ActiveTool::Eyedropper => self.t(TextKey::Eyedropper),
                    };
                    ui.label(
                        egui::RichText::new(format!(
                            "{tool_name}  ·  {} px  ·  {}%",
                            self.brush.size.round() as u32,
                            (self.brush.opacity * 100.0).round() as u32
                        ))
                        .size(11.5)
                        .color(TEXT_MUTED),
                    );
                    ui.separator();
                    ui.label(
                        egui::RichText::new(format!(
                            "{} × {} px",
                            self.project.width, self.project.height
                        ))
                        .size(11.5)
                        .color(TEXT_MUTED),
                    );
                    ui.separator();
                    ui.label(
                        egui::RichText::new(format!(
                            "{} {} / {}",
                            self.t(TextKey::FrameLabel),
                            self.project.active_frame + 1,
                            self.project.frames.len()
                        ))
                        .size(11.5)
                        .color(TEXT_MUTED),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(format!("{:.0}%", self.zoom * 100.0))
                                .size(11.5)
                                .color(TEXT_PRIMARY),
                        );
                    });
                });
            });
    }

    fn render_canvas_viewport(&mut self, ui: &mut egui::Ui) {
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(BG_CANVAS_SURROUND))
            .show(ui, |ui| {
                let available = ui.available_size();
                let (viewport_rect, response) =
                    ui.allocate_exact_size(available, egui::Sense::click_and_drag());
                ui.painter()
                    .rect_filled(viewport_rect, 0.0, BG_CANVAS_SURROUND);

                if response.hovered() {
                    let scroll_y = ui.input(|i| i.smooth_scroll_delta.y);
                    if scroll_y.abs() > f32::EPSILON {
                        let factor = if scroll_y > 0.0 { 1.1 } else { 0.9 };
                        self.zoom = (self.zoom * factor).clamp(0.2, 12.0);
                    }
                }

                let space_held = ui.input(|i| i.key_down(egui::Key::Space));
                if response.dragged_by(egui::PointerButton::Middle)
                    || (space_held && response.dragged_by(egui::PointerButton::Primary))
                {
                    self.pan += response.drag_delta();
                }

                let canvas_w = self.project.width as f32;
                let canvas_h = self.project.height as f32;
                let base_scale = ((available.x - 48.0) / canvas_w)
                    .min((available.y - 48.0) / canvas_h)
                    .max(0.1);
                let scale = base_scale * self.zoom;
                let draw_size = Vec2::new(canvas_w * scale, canvas_h * scale);
                let canvas_rect =
                    Rect::from_center_size(viewport_rect.center() + self.pan, draw_size);

                ui.painter().rect_stroke(
                    canvas_rect.expand(1.0),
                    0.0,
                    Stroke::new(1.0, Color32::from_rgb(12, 14, 18)),
                    egui::StrokeKind::Outside,
                );

                if let Some(tex) = &self.canvas_texture {
                    ui.painter().image(
                        tex.id(),
                        canvas_rect,
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );
                }

                if !space_held {
                    self.handle_canvas_tool_input(ui, &response, canvas_rect, scale);
                }

                if let (Some(a), Some(b)) = (self.ruler_anchor, self.ruler_current) {
                    let to_screen = |cp: Pos2| -> Pos2 {
                        Pos2::new(
                            canvas_rect.min.x + cp.x * scale,
                            canvas_rect.min.y + cp.y * scale,
                        )
                    };
                    ui.painter()
                        .line_segment([to_screen(a), to_screen(b)], Stroke::new(1.5, ACCENT_BLUE));
                }

                if !self.is_playing
                    && matches!(self.tool, ActiveTool::Brush | ActiveTool::Eraser)
                    && let Some(hover_pos) = response.hover_pos()
                    && canvas_rect.contains(hover_pos)
                {
                    let cursor_radius = (self.brush.size * 0.5 * scale).max(1.5);
                    ui.painter().circle_stroke(
                        hover_pos,
                        cursor_radius,
                        Stroke::new(1.1, Color32::from_rgba_unmultiplied(40, 44, 52, 190)),
                    );
                }
            });
    }

    fn handle_canvas_tool_input(
        &mut self,
        ui: &egui::Ui,
        response: &egui::Response,
        canvas_rect: Rect,
        scale: f32,
    ) {
        if self.is_playing {
            self.finish_active_stroke();
            self.ruler_anchor = None;
            self.ruler_current = None;
            return;
        }

        let to_canvas = |screen_pos: Pos2| -> Pos2 {
            Pos2::new(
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
                    } => points.push(*pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed: false,
                        ..
                    } => {
                        points.push(*pos);
                        released = true;
                    }
                    egui::Event::PointerMoved(pos) => points.push(*pos),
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

        match self.tool {
            ActiveTool::Brush | ActiveTool::Eraser => {
                if !self.is_drawing && pressed_inside {
                    if let Some(layer) = self.project.active_layer_ref() {
                        self.active_stroke = Some(StrokeRecorder::begin(
                            self.project.active_frame,
                            self.project.active_layer,
                            &layer.buffer,
                        ));
                    }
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
                    self.finish_active_stroke();
                }
            }
            ActiveTool::Ruler => {
                if self.ruler_anchor.is_none()
                    && pressed_inside
                    && let Some(pos) = response.interact_pointer_pos()
                {
                    let cp = to_canvas(pos);
                    self.ruler_anchor = Some(cp);
                    self.ruler_current = Some(cp);
                }
                if self.ruler_anchor.is_some()
                    && let Some(pos) = samples.last().copied()
                {
                    self.ruler_current = Some(to_canvas(pos));
                }
                if (released || !primary_down)
                    && let (Some(a), Some(b)) =
                        (self.ruler_anchor.take(), self.ruler_current.take())
                    && let Some(layer) = self.project.active_layer_ref()
                {
                    let mut rec = StrokeRecorder::begin(
                        self.project.active_frame,
                        self.project.active_layer,
                        &layer.buffer,
                    );
                    let dirty = self
                        .project
                        .draw_stroke_segment(a.x, a.y, b.x, b.y, &self.brush);
                    rec.record_dirty(dirty);
                    if let Some(layer_after) = self.project.active_layer_ref()
                        && let Some(delta) = rec.finish(&layer_after.buffer)
                    {
                        self.history.push(delta);
                    }
                    self.record_dirty(dirty);
                }
            }
            ActiveTool::Bucket => {
                if response.clicked()
                    && let Some(pos) = response.interact_pointer_pos()
                    && canvas_rect.contains(pos)
                {
                    let cp = to_canvas(pos);
                    let px = (cp.x.floor() as i32).clamp(0, self.project.width as i32 - 1) as u32;
                    let py = (cp.y.floor() as i32).clamp(0, self.project.height as i32 - 1) as u32;
                    if let Some(delta) = self.project.flood_fill_active_layer(
                        px,
                        py,
                        self.fg_color,
                        self.bucket_tolerance,
                    ) {
                        self.record_dirty(Some(delta.rect));
                        self.history.push(delta);
                    }
                }
            }
            ActiveTool::Eyedropper => {
                if (pressed_inside || response.clicked())
                    && let Some(pos) = response.interact_pointer_pos()
                    && canvas_rect.contains(pos)
                {
                    let cp = to_canvas(pos);
                    let px = (cp.x.floor() as i32).clamp(0, self.project.width as i32 - 1) as u32;
                    let py = (cp.y.floor() as i32).clamp(0, self.project.height as i32 - 1) as u32;
                    if let Some(composite) = &self.composite_cache
                        && let Some(picked) = composite.pixel(px, py)
                    {
                        self.set_fg_color(picked);
                    }
                }
            }
        }
    }
}

impl eframe::App for LelesketchApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.handle_shortcuts(&ctx);
        self.advance_playback(&ctx);
        self.sync_texture(&ctx);

        self.render_top_bar(ui);
        self.render_status_bar(ui);
        self.render_timeline_panel(ui);
        self.render_tool_dock(ui);
        self.render_right_dock(ui);
        self.render_canvas_viewport(ui);

        if self.pending_dirty.is_some() {
            self.sync_texture(&ctx);
        }
    }
}
