//! Desktop UI shell for `lelesketch` powered by `eframe` (`egui` + `wgpu`).

mod color_wheel;
mod icons;
mod panels;
mod theme;

use color_wheel::ColorWheelState;
use eframe::egui::{self, Color32, Pos2, Rect, Sense, Stroke, Vec2};
use icons::{IconKind, icon_button};
use lelesketch_core::{
    BrushMode, BrushPreset, BrushSettings, CanvasBuffer, DirtyRect, FloatingTransform,
    HistoryStack, Language, PixelDelta, Project, Rgba, SelectionMask, StrokeRecorder, TextKey,
};
use theme::{
    ACCENT_BLUE, BG_CANVAS_SURROUND, BG_PANEL, BG_PANEL_DARK, BORDER_SUBTLE, TEXT_MUTED,
    TEXT_PRIMARY, apply_studio_theme, scrub_bar,
};

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1360.0, 860.0])
            .with_min_inner_size([920.0, 620.0])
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
pub(crate) enum ActiveTool {
    MoveTransform,
    RectSelect,
    LassoSelect,
    Brush,
    Eraser,
    Bucket,
    Ruler,
    Eyedropper,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TransformDragMode {
    Move,
    ScaleCorner(usize),
    Rotate,
}

pub(crate) struct LelesketchApp {
    pub(crate) project: Project,
    pub(crate) tool: ActiveTool,
    pub(crate) active_preset: Option<BrushPreset>,
    pub(crate) brush: BrushSettings,
    pub(crate) fg_color: Rgba,
    pub(crate) bg_color: Rgba,
    pub(crate) bucket_tolerance: u8,
    pub(crate) color_wheel: ColorWheelState,
    pub(crate) language: Language,
    pub(crate) is_playing: bool,
    pub(crate) playback_accumulator: f32,
    pub(crate) history: HistoryStack,
    pub(crate) active_stroke: Option<StrokeRecorder>,
    pub(crate) selection: Option<SelectionMask>,
    pub(crate) selection_outline: Vec<Pos2>,
    rect_select_anchor: Option<Pos2>,
    rect_select_current: Option<Pos2>,
    lasso_points: Vec<Pos2>,
    clipboard: Option<(CanvasBuffer, f32, f32)>,
    pub(crate) floating_transform: Option<FloatingTransform>,
    transform_snapshot: Option<(u64, usize, CanvasBuffer)>,
    transform_drag: Option<(TransformDragMode, Pos2)>,
    ruler_anchor: Option<Pos2>,
    ruler_current: Option<Pos2>,
    pub(crate) renaming_layer: Option<usize>,
    pub(crate) rename_buffer: String,
    canvas_texture: Option<egui::TextureHandle>,
    underlay_cache: Option<CanvasBuffer>,
    composite_cache: Option<CanvasBuffer>,
    full_rebuild_needed: bool,
    pending_dirty: Option<DirtyRect>,
    patch_rgba: Vec<u8>,
    pub(crate) is_drawing: bool,
    pub(crate) stroke_p0: Option<Pos2>,
    pub(crate) stroke_p1: Option<Pos2>,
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
            selection: None,
            selection_outline: Vec::new(),
            rect_select_anchor: None,
            rect_select_current: None,
            lasso_points: Vec::new(),
            clipboard: None,
            floating_transform: None,
            transform_snapshot: None,
            transform_drag: None,
            ruler_anchor: None,
            ruler_current: None,
            renaming_layer: None,
            rename_buffer: String::new(),
            canvas_texture: None,
            underlay_cache: None,
            composite_cache: None,
            full_rebuild_needed: true,
            pending_dirty: None,
            patch_rgba: Vec::new(),
            is_drawing: false,
            stroke_p0: None,
            stroke_p1: None,
            zoom: 1.0,
            pan: Vec2::ZERO,
        }
    }

    pub(crate) fn t(&self, key: TextKey) -> &'static str {
        self.language.text(key)
    }

    pub(crate) fn invalidate_full_canvas(&mut self) {
        self.full_rebuild_needed = true;
        self.pending_dirty = None;
    }

    pub(crate) fn set_fg_color(&mut self, color: Rgba) {
        self.fg_color = color;
        self.brush.color = color;
        self.color_wheel.set_from_rgba(color);
    }

    pub(crate) fn swap_fg_bg(&mut self) {
        std::mem::swap(&mut self.fg_color, &mut self.bg_color);
        self.brush.color = self.fg_color;
        self.color_wheel.set_from_rgba(self.fg_color);
    }

    pub(crate) fn select_tool(&mut self, tool: ActiveTool) {
        if tool != ActiveTool::MoveTransform {
            self.commit_floating_transform();
        }
        self.tool = tool;
        self.is_drawing = false;
        self.stroke_p0 = None;
        self.stroke_p1 = None;
        self.ruler_anchor = None;
        self.ruler_current = None;
        self.rect_select_anchor = None;
        self.rect_select_current = None;
        self.lasso_points.clear();

        match tool {
            ActiveTool::Eraser => self.brush.mode = BrushMode::Eraser,
            ActiveTool::Brush | ActiveTool::Ruler => {
                self.brush.mode = BrushMode::Brush;
                self.brush.color = self.fg_color;
            }
            _ => {}
        }
    }

    fn begin_floating_transform(&mut self) {
        if self.floating_transform.is_some() {
            return;
        }
        let Some(layer) = self.project.active_layer_ref() else {
            return;
        };
        if layer.locked {
            return;
        }
        let before_buf = layer
            .resolved_cel(self.project.active_frame)
            .map(|(_, b)| b.clone())
            .unwrap_or_else(|| CanvasBuffer::new(self.project.width, self.project.height));
        let sel = self.selection.take();
        self.selection_outline.clear();

        if let Some((layer_id, cel)) = self.project.ensure_active_cel_mut() {
            // If cel was newly created from a held frame, copy the resolved pixels into it first.
            if !cel.has_ink() && before_buf.has_ink() {
                *cel = before_buf.clone();
            }
            if let Some(xform) = FloatingTransform::lift_from_buffer(cel, sel.as_ref()) {
                self.transform_snapshot = Some((layer_id, self.project.active_frame, before_buf));
                self.floating_transform = Some(xform);
                self.invalidate_full_canvas();
            }
        }
    }

    pub(crate) fn commit_floating_transform(&mut self) {
        let Some(xform) = self.floating_transform.take() else {
            return;
        };
        let snapshot = self.transform_snapshot.take();
        self.transform_drag = None;

        if let Some((layer_id, frame_idx, before_buf)) = snapshot
            && let Some(layer) = self.project.layers.iter_mut().find(|l| l.id == layer_id)
        {
            let cel = layer.ensure_cel_mut(frame_idx, self.project.width, self.project.height);
            xform.render_into(cel, 1.0);
            let rect = cel.full_rect();
            let before_rgba = before_buf.as_bytes().to_vec();
            let after_rgba = cel.as_bytes().to_vec();
            if before_rgba != after_rgba {
                self.history.push(PixelDelta {
                    layer_id,
                    frame_idx,
                    rect,
                    before_rgba,
                    after_rgba,
                });
            }
        }
        self.invalidate_full_canvas();
    }

    fn cancel_floating_transform(&mut self) {
        let Some(_) = self.floating_transform.take() else {
            return;
        };
        self.transform_drag = None;
        if let Some((layer_id, frame_idx, before_buf)) = self.transform_snapshot.take()
            && let Some(layer) = self.project.layers.iter_mut().find(|l| l.id == layer_id)
        {
            layer.cels.insert(frame_idx, before_buf);
        }
        self.invalidate_full_canvas();
    }

    fn copy_selection(&mut self) {
        let Some(sel) = &self.selection else {
            return;
        };
        if let Some(cel) = self.project.active_cel_ref()
            && let Some(copied) = sel.copy_from(cel)
        {
            self.clipboard = Some((copied, sel.bounds.x as f32, sel.bounds.y as f32));
        }
    }

    fn cut_selection(&mut self) {
        self.copy_selection();
        self.delete_selection_pixels();
    }

    fn delete_selection_pixels(&mut self) {
        let Some(sel) = self.selection.clone() else {
            return;
        };
        let frame_idx = self.project.active_frame;
        let Some((layer_id, cel)) = self.project.ensure_active_cel_mut() else {
            return;
        };
        let snapshot = cel.clone();
        if let Some(rect) = sel.clear_on(cel) {
            let mut before_rgba = Vec::new();
            let mut after_rgba = Vec::new();
            snapshot.write_region_rgba(rect, &mut before_rgba);
            cel.write_region_rgba(rect, &mut after_rgba);
            self.history.push(PixelDelta {
                layer_id,
                frame_idx,
                rect,
                before_rgba,
                after_rgba,
            });
            self.invalidate_full_canvas();
        }
    }

    fn paste_clipboard(&mut self) {
        let Some((buf, ox, oy)) = self.clipboard.clone() else {
            return;
        };
        self.commit_floating_transform();
        self.selection = None;
        self.selection_outline.clear();
        let frame_idx = self.project.active_frame;
        if let Some((layer_id, cel)) = self.project.ensure_active_cel_mut() {
            self.transform_snapshot = Some((layer_id, frame_idx, cel.clone()));
            self.floating_transform = Some(FloatingTransform::new(buf, ox + 12.0, oy + 12.0));
            self.tool = ActiveTool::MoveTransform;
            self.invalidate_full_canvas();
        }
    }

    fn perform_undo(&mut self) {
        self.cancel_floating_transform();
        if let Some(delta) = self.history.pop_undo()
            && self.project.apply_delta(&delta, true)
        {
            self.is_playing = false;
            self.invalidate_full_canvas();
        }
    }

    fn perform_redo(&mut self) {
        self.cancel_floating_transform();
        if let Some(delta) = self.history.pop_redo()
            && self.project.apply_delta(&delta, false)
        {
            self.is_playing = false;
            self.invalidate_full_canvas();
        }
    }

    fn finish_active_stroke(&mut self) {
        if let (Some(p0), Some(p1)) = (self.stroke_p0, self.stroke_p1) {
            let mid = p0.lerp(p1, 0.5);
            let dirty = self.project.draw_stroke_segment(
                mid.x,
                mid.y,
                p1.x,
                p1.y,
                &self.brush,
                self.selection.as_ref(),
            );
            self.record_dirty(dirty);
        }
        if let Some(recorder) = self.active_stroke.take()
            && let Some(layer) = self
                .project
                .layers
                .iter()
                .find(|l| l.id == recorder.layer_id)
            && let Some(cel) = layer.cels.get(&recorder.frame_idx)
            && let Some(delta) = recorder.finish(cel)
        {
            self.history.push(delta);
        }
        self.is_drawing = false;
        self.stroke_p0 = None;
        self.stroke_p1 = None;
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
            } else if cmd && i.key_pressed(egui::Key::C) {
                self.copy_selection();
            } else if cmd && i.key_pressed(egui::Key::X) {
                self.cut_selection();
            } else if cmd && i.key_pressed(egui::Key::V) {
                self.paste_clipboard();
            } else if cmd && i.key_pressed(egui::Key::D) {
                self.selection = None;
                self.selection_outline.clear();
            } else if i.key_pressed(egui::Key::Enter) && self.floating_transform.is_some() {
                self.commit_floating_transform();
            } else if i.key_pressed(egui::Key::Escape) {
                if self.floating_transform.is_some() {
                    self.cancel_floating_transform();
                } else {
                    self.selection = None;
                    self.selection_outline.clear();
                }
            } else if (i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace))
                && self.selection.is_some()
            {
                self.delete_selection_pixels();
            } else if i.key_pressed(egui::Key::V) {
                self.select_tool(ActiveTool::MoveTransform);
            } else if i.key_pressed(egui::Key::M) {
                self.select_tool(ActiveTool::RectSelect);
            } else if i.key_pressed(egui::Key::Q) {
                self.select_tool(ActiveTool::LassoSelect);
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
            }
        });
    }

    fn advance_playback(&mut self, ctx: &egui::Context) {
        if !self.is_playing || self.project.frame_count() <= 1 {
            return;
        }
        let dt = ctx.input(|i| i.stable_dt).min(0.1);
        let base_frame_secs = 1.0 / self.project.fps.max(1.0);
        let hold = self
            .project
            .frame_holds
            .get(self.project.active_frame)
            .copied()
            .unwrap_or(1)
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
        if self.floating_transform.is_some() {
            // Composite with active floating transform on top of active layer
            let mut composite = self.project.render_underlay(!self.is_playing);
            for (idx, layer) in self
                .project
                .layers
                .iter()
                .enumerate()
                .skip(self.project.active_layer)
            {
                if !layer.visible {
                    continue;
                }
                let mut cel = layer
                    .resolved_cel(self.project.active_frame)
                    .map(|(_, b)| b.clone())
                    .unwrap_or_else(|| CanvasBuffer::new(self.project.width, self.project.height));
                if idx == self.project.active_layer
                    && let Some(xform) = &self.floating_transform
                {
                    xform.render_into(&mut cel, 1.0);
                }
                composite.composite_over_with_mode(&cel, layer.opacity, None, layer.blend_mode);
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
            self.composite_cache = Some(composite);
            self.full_rebuild_needed = false;
            self.pending_dirty = None;
            return;
        }

        if self.full_rebuild_needed || self.canvas_texture.is_none() {
            let underlay = self.project.render_underlay(!self.is_playing);
            let mut composite = underlay.clone();
            for layer in self.project.layers.iter().skip(self.project.active_layer) {
                if layer.visible
                    && let Some((_, cel)) = layer.resolved_cel(self.project.active_frame)
                {
                    composite.composite_over_with_mode(cel, layer.opacity, None, layer.blend_mode);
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
                    ui.label(
                        egui::RichText::new(self.t(TextKey::AppTitle))
                            .strong()
                            .size(13.0)
                            .color(TEXT_PRIMARY),
                    );
                    ui.separator();

                    let undo_tip = format!("{} (Ctrl+Z)", self.t(TextKey::Undo));
                    if icon_button(
                        ui,
                        IconKind::Undo,
                        22.0,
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
                        22.0,
                        false,
                        self.history.can_redo(),
                        &redo_tip,
                    )
                    .clicked()
                    {
                        self.perform_redo();
                    }

                    if ui
                        .add(
                            egui::Button::new(self.t(TextKey::ClearLayer))
                                .min_size(Vec2::new(0.0, 22.0)),
                        )
                        .clicked()
                        && let Some(delta) = self.project.clear_active_cel()
                    {
                        self.history.push(delta);
                        self.invalidate_full_canvas();
                    }

                    ui.separator();

                    match self.tool {
                        ActiveTool::MoveTransform => {
                            if self.floating_transform.is_some() {
                                if ui
                                    .add(
                                        egui::Button::new(self.t(TextKey::FlipHorizontal))
                                            .min_size(Vec2::new(0.0, 22.0)),
                                    )
                                    .clicked()
                                    && let Some(xform) = &mut self.floating_transform
                                {
                                    xform.flip_x = !xform.flip_x;
                                    self.invalidate_full_canvas();
                                }
                                if ui
                                    .add(
                                        egui::Button::new(self.t(TextKey::FlipVertical))
                                            .min_size(Vec2::new(0.0, 22.0)),
                                    )
                                    .clicked()
                                    && let Some(xform) = &mut self.floating_transform
                                {
                                    xform.flip_y = !xform.flip_y;
                                    self.invalidate_full_canvas();
                                }
                                if ui
                                    .add(
                                        egui::Button::new(self.t(TextKey::Apply))
                                            .selected(true)
                                            .min_size(Vec2::new(0.0, 22.0)),
                                    )
                                    .clicked()
                                {
                                    self.commit_floating_transform();
                                }
                                if ui
                                    .add(
                                        egui::Button::new(self.t(TextKey::Cancel))
                                            .min_size(Vec2::new(0.0, 22.0)),
                                    )
                                    .clicked()
                                {
                                    self.cancel_floating_transform();
                                }
                            } else {
                                if ui
                                    .add(
                                        egui::Button::new(self.t(TextKey::FlipHorizontal))
                                            .min_size(Vec2::new(0.0, 22.0)),
                                    )
                                    .clicked()
                                    && let Some(delta) = self.project.flip_active_cel(true)
                                {
                                    self.history.push(delta);
                                    self.invalidate_full_canvas();
                                }
                                if ui
                                    .add(
                                        egui::Button::new(self.t(TextKey::FlipVertical))
                                            .min_size(Vec2::new(0.0, 22.0)),
                                    )
                                    .clicked()
                                    && let Some(delta) = self.project.flip_active_cel(false)
                                {
                                    self.history.push(delta);
                                    self.invalidate_full_canvas();
                                }
                            }
                        }
                        ActiveTool::RectSelect | ActiveTool::LassoSelect => {
                            let has_sel = self.selection.is_some();
                            if ui
                                .add_enabled(
                                    has_sel,
                                    egui::Button::new(self.t(TextKey::Copy))
                                        .min_size(Vec2::new(0.0, 22.0)),
                                )
                                .clicked()
                            {
                                self.copy_selection();
                            }
                            if ui
                                .add_enabled(
                                    has_sel,
                                    egui::Button::new(self.t(TextKey::Cut))
                                        .min_size(Vec2::new(0.0, 22.0)),
                                )
                                .clicked()
                            {
                                self.cut_selection();
                            }
                            if ui
                                .add_enabled(
                                    self.clipboard.is_some(),
                                    egui::Button::new(self.t(TextKey::Paste))
                                        .min_size(Vec2::new(0.0, 22.0)),
                                )
                                .clicked()
                            {
                                self.paste_clipboard();
                            }
                            if ui
                                .add_enabled(
                                    has_sel,
                                    egui::Button::new(self.t(TextKey::Deselect))
                                        .min_size(Vec2::new(0.0, 22.0)),
                                )
                                .clicked()
                            {
                                self.selection = None;
                                self.selection_outline.clear();
                            }
                        }
                        ActiveTool::Brush | ActiveTool::Eraser | ActiveTool::Ruler => {
                            let mut op_pct = self.brush.opacity * 100.0;
                            let op_txt = format!("{:.0}%", op_pct);
                            if scrub_bar(
                                ui,
                                Vec2::new(146.0, 22.0),
                                self.t(TextKey::Opacity),
                                &op_txt,
                                &mut op_pct,
                                5.0..=100.0,
                            ) {
                                self.brush.opacity = (op_pct / 100.0).clamp(0.05, 1.0);
                            }

                            let size_txt = format!("{:.0} px", self.brush.size);
                            scrub_bar(
                                ui,
                                Vec2::new(136.0, 22.0),
                                self.t(TextKey::BrushSize),
                                &size_txt,
                                &mut self.brush.size,
                                1.0..=96.0,
                            );

                            let mut hard_pct = self.brush.hardness * 100.0;
                            let hard_txt = format!("{:.0}%", hard_pct);
                            if scrub_bar(
                                ui,
                                Vec2::new(136.0, 22.0),
                                self.t(TextKey::Hardness),
                                &hard_txt,
                                &mut hard_pct,
                                0.0..=100.0,
                            ) {
                                self.brush.hardness = (hard_pct / 100.0).clamp(0.0, 1.0);
                            }
                        }
                        ActiveTool::Bucket => {
                            let mut tol = f32::from(self.bucket_tolerance);
                            let tol_txt = format!("{:.0}", tol);
                            if scrub_bar(
                                ui,
                                Vec2::new(160.0, 22.0),
                                self.t(TextKey::Tolerance),
                                &tol_txt,
                                &mut tol,
                                0.0..=120.0,
                            ) {
                                self.bucket_tolerance = tol.round().clamp(0.0, 255.0) as u8;
                            }
                        }
                        ActiveTool::Eyedropper => {
                            ui.label(
                                egui::RichText::new(self.t(TextKey::Eyedropper))
                                    .size(12.0)
                                    .color(TEXT_MUTED),
                            );
                        }
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(
                                egui::Button::new(self.language.code())
                                    .min_size(Vec2::new(46.0, 22.0)),
                            )
                            .clicked()
                        {
                            self.language = self.language.toggle();
                        }
                        ui.label(
                            egui::RichText::new(self.t(TextKey::Language))
                                .size(11.5)
                                .color(TEXT_MUTED),
                        );

                        ui.separator();
                        let fit_tip = self.t(TextKey::ResetView);
                        if icon_button(ui, IconKind::FitView, 22.0, false, true, fit_tip).clicked()
                        {
                            self.zoom = 1.0;
                            self.pan = Vec2::ZERO;
                        }

                        let onion_tip = self.t(TextKey::OnionSkin);
                        if icon_button(
                            ui,
                            IconKind::OnionSkin,
                            22.0,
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
            .default_size(46.0)
            .resizable(false)
            .frame(
                egui::Frame::NONE
                    .fill(BG_PANEL)
                    .inner_margin(egui::Margin::symmetric(5, 8))
                    .stroke(Stroke::new(1.0, BORDER_SUBTLE)),
            )
            .show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    let tools = [
                        (
                            ActiveTool::MoveTransform,
                            IconKind::Move,
                            TextKey::MoveTransform,
                            "V",
                        ),
                        (
                            ActiveTool::RectSelect,
                            IconKind::RectSelect,
                            TextKey::RectSelect,
                            "M",
                        ),
                        (
                            ActiveTool::LassoSelect,
                            IconKind::Lasso,
                            TextKey::LassoSelect,
                            "Q",
                        ),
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
                    for (idx, (tool, icon, label_key, key_hint)) in tools.iter().enumerate() {
                        if idx == 3 {
                            ui.separator();
                        }
                        let tip = format!("{} ({key_hint})", self.t(*label_key));
                        if icon_button(ui, *icon, 32.0, self.tool == *tool, true, &tip).clicked() {
                            self.select_tool(*tool);
                        }
                        ui.add_space(2.0);
                    }

                    ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
                        ui.add_space(4.0);
                        let swap_tip = format!("{} (X)", self.t(TextKey::SwapColors));
                        let (swatch_rect, swatch_resp) =
                            ui.allocate_exact_size(Vec2::splat(34.0), Sense::click());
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
                        ActiveTool::MoveTransform => self.t(TextKey::MoveTransform),
                        ActiveTool::RectSelect => self.t(TextKey::RectSelect),
                        ActiveTool::LassoSelect => self.t(TextKey::LassoSelect),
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
                        .size(11.0)
                        .color(TEXT_MUTED),
                    );
                    ui.separator();
                    ui.label(
                        egui::RichText::new(format!(
                            "{} × {} px",
                            self.project.width, self.project.height
                        ))
                        .size(11.0)
                        .color(TEXT_MUTED),
                    );
                    ui.separator();
                    ui.label(
                        egui::RichText::new(format!(
                            "{} {} / {}",
                            self.t(TextKey::FrameLabel),
                            self.project.active_frame + 1,
                            self.project.frame_count()
                        ))
                        .size(11.0)
                        .color(TEXT_MUTED),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(format!("{:.0}%", self.zoom * 100.0))
                                .size(11.0)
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
                    ui.allocate_exact_size(available, Sense::click_and_drag());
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

                let to_screen = |cp: Pos2| -> Pos2 {
                    Pos2::new(
                        canvas_rect.min.x + cp.x * scale,
                        canvas_rect.min.y + cp.y * scale,
                    )
                };

                ui.painter().rect_filled(
                    canvas_rect.translate(Vec2::new(0.0, 3.0)),
                    0.0,
                    Color32::from_rgba_unmultiplied(0, 0, 0, 90),
                );

                if let Some(tex) = &self.canvas_texture {
                    ui.painter().image(
                        tex.id(),
                        canvas_rect,
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );
                }

                ui.painter().rect_stroke(
                    canvas_rect,
                    0.0,
                    Stroke::new(1.0, Color32::from_rgb(14, 16, 20)),
                    egui::StrokeKind::Outside,
                );

                if !space_held {
                    self.handle_canvas_tool_input(ui, &response, canvas_rect, scale);
                }

                // Active selection overlay
                if !self.selection_outline.is_empty() {
                    let screen_pts: Vec<Pos2> = self
                        .selection_outline
                        .iter()
                        .map(|&p| to_screen(p))
                        .collect();
                    ui.painter().add(egui::Shape::closed_line(
                        screen_pts.clone(),
                        Stroke::new(2.0, Color32::from_rgb(20, 24, 30)),
                    ));
                    ui.painter().add(egui::Shape::closed_line(
                        screen_pts,
                        Stroke::new(1.2, ACCENT_BLUE),
                    ));
                }

                // Live marquee / lasso preview while dragging
                if let (Some(a), Some(b)) = (self.rect_select_anchor, self.rect_select_current) {
                    let r = Rect::from_two_pos(to_screen(a), to_screen(b));
                    ui.painter().rect_stroke(
                        r,
                        0.0,
                        Stroke::new(1.2, ACCENT_BLUE),
                        egui::StrokeKind::Outside,
                    );
                }
                if self.lasso_points.len() >= 2 {
                    let pts: Vec<Pos2> = self.lasso_points.iter().map(|&p| to_screen(p)).collect();
                    ui.painter()
                        .add(egui::Shape::line(pts, Stroke::new(1.4, ACCENT_BLUE)));
                }

                // Floating transform bounding box + handles
                if let Some(xform) = &self.floating_transform {
                    let corners = xform.corners().map(|(x, y)| to_screen(Pos2::new(x, y)));
                    ui.painter().add(egui::Shape::closed_line(
                        corners.to_vec(),
                        Stroke::new(1.2, ACCENT_BLUE),
                    ));
                    let top_mid = corners[0].lerp(corners[1], 0.5);
                    let (cx, cy) = xform.center();
                    let center_screen = to_screen(Pos2::new(cx, cy));
                    let up_dir = (top_mid - center_screen).normalized();
                    let rot_knob = top_mid + up_dir * 20.0;
                    ui.painter()
                        .line_segment([top_mid, rot_knob], Stroke::new(1.2, ACCENT_BLUE));
                    ui.painter().circle(
                        rot_knob,
                        4.5,
                        Color32::WHITE,
                        Stroke::new(1.2, ACCENT_BLUE),
                    );
                    for c in corners {
                        ui.painter().rect(
                            Rect::from_center_size(c, Vec2::splat(7.0)),
                            1.0,
                            Color32::WHITE,
                            Stroke::new(1.2, ACCENT_BLUE),
                            egui::StrokeKind::Outside,
                        );
                    }
                }

                if let (Some(a), Some(b)) = (self.ruler_anchor, self.ruler_current) {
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
        let to_screen = |cp: Pos2| -> Pos2 {
            Pos2::new(
                canvas_rect.min.x + cp.x * scale,
                canvas_rect.min.y + cp.y * scale,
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
            ActiveTool::MoveTransform => {
                if self.floating_transform.is_none() && pressed_inside {
                    self.begin_floating_transform();
                }
                if let Some(xform) = &mut self.floating_transform {
                    if self.transform_drag.is_none()
                        && pressed_inside
                        && let Some(sp) = response.interact_pointer_pos()
                    {
                        let corners = xform.corners().map(|(x, y)| to_screen(Pos2::new(x, y)));
                        let top_mid = corners[0].lerp(corners[1], 0.5);
                        let (cx, cy) = xform.center();
                        let center_s = to_screen(Pos2::new(cx, cy));
                        let rot_knob = top_mid + (top_mid - center_s).normalized() * 20.0;

                        let mode = if sp.distance(rot_knob) <= 12.0 {
                            TransformDragMode::Rotate
                        } else if let Some((c_idx, _)) = corners
                            .iter()
                            .enumerate()
                            .find(|(_, c)| sp.distance(**c) <= 10.0)
                        {
                            TransformDragMode::ScaleCorner(c_idx)
                        } else {
                            TransformDragMode::Move
                        };
                        self.transform_drag = Some((mode, to_canvas(sp)));
                    }

                    if let Some((mode, prev_cp)) = self.transform_drag
                        && let Some(sp) = samples.last().copied()
                    {
                        let cur_cp = to_canvas(sp);
                        match mode {
                            TransformDragMode::Move => {
                                let delta = cur_cp - prev_cp;
                                xform.translate_x += delta.x;
                                xform.translate_y += delta.y;
                            }
                            TransformDragMode::Rotate => {
                                let (cx, cy) = xform.center();
                                let a0 = (prev_cp.y - cy).atan2(prev_cp.x - cx);
                                let a1 = (cur_cp.y - cy).atan2(cur_cp.x - cx);
                                xform.rotation_rad += a1 - a0;
                            }
                            TransformDragMode::ScaleCorner(_) => {
                                let (cx, cy) = xform.center();
                                let d0 = ((prev_cp.x - cx).powi(2) + (prev_cp.y - cy).powi(2))
                                    .sqrt()
                                    .max(4.0);
                                let d1 = ((cur_cp.x - cx).powi(2) + (cur_cp.y - cy).powi(2))
                                    .sqrt()
                                    .max(4.0);
                                let ratio = (d1 / d0).clamp(0.5, 2.0);
                                xform.scale_x = (xform.scale_x * ratio).clamp(0.08, 8.0);
                                xform.scale_y = (xform.scale_y * ratio).clamp(0.08, 8.0);
                            }
                        }
                        self.transform_drag = Some((mode, cur_cp));
                    }
                    if released || !primary_down {
                        self.transform_drag = None;
                    }
                }
            }
            ActiveTool::RectSelect => {
                if self.rect_select_anchor.is_none()
                    && pressed_inside
                    && let Some(sp) = response.interact_pointer_pos()
                {
                    let cp = to_canvas(sp);
                    self.rect_select_anchor = Some(cp);
                    self.rect_select_current = Some(cp);
                }
                if self.rect_select_anchor.is_some()
                    && let Some(sp) = samples.last().copied()
                {
                    self.rect_select_current = Some(to_canvas(sp));
                }
                if (released || !primary_down)
                    && let (Some(a), Some(b)) = (
                        self.rect_select_anchor.take(),
                        self.rect_select_current.take(),
                    )
                {
                    let sel = SelectionMask::from_rect(
                        a.x.round() as i32,
                        a.y.round() as i32,
                        b.x.round() as i32,
                        b.y.round() as i32,
                        self.project.width,
                        self.project.height,
                    );
                    if let Some(s) = &sel {
                        let x0 = s.bounds.x as f32;
                        let y0 = s.bounds.y as f32;
                        let x1 = (s.bounds.x + s.bounds.width) as f32;
                        let y1 = (s.bounds.y + s.bounds.height) as f32;
                        self.selection_outline = vec![
                            Pos2::new(x0, y0),
                            Pos2::new(x1, y0),
                            Pos2::new(x1, y1),
                            Pos2::new(x0, y1),
                        ];
                    } else {
                        self.selection_outline.clear();
                    }
                    self.selection = sel;
                }
            }
            ActiveTool::LassoSelect => {
                if self.lasso_points.is_empty()
                    && pressed_inside
                    && let Some(sp) = response.interact_pointer_pos()
                {
                    self.lasso_points.push(to_canvas(sp));
                }
                if !self.lasso_points.is_empty() {
                    for sp in samples {
                        let cp = to_canvas(sp);
                        if self
                            .lasso_points
                            .last()
                            .is_none_or(|last| last.distance(cp) >= 2.0)
                        {
                            self.lasso_points.push(cp);
                        }
                    }
                }
                if (released || !primary_down) && !self.lasso_points.is_empty() {
                    let pts: Vec<(f32, f32)> =
                        self.lasso_points.iter().map(|p| (p.x, p.y)).collect();
                    let sel =
                        SelectionMask::from_polygon(&pts, self.project.width, self.project.height);
                    if sel.is_some() {
                        self.selection_outline = std::mem::take(&mut self.lasso_points);
                    } else {
                        self.lasso_points.clear();
                        self.selection_outline.clear();
                    }
                    self.selection = sel;
                }
            }
            ActiveTool::Brush | ActiveTool::Eraser => {
                if !self.is_drawing && pressed_inside {
                    let before_buf = self.project.active_cel_ref().cloned().unwrap_or_else(|| {
                        CanvasBuffer::new(self.project.width, self.project.height)
                    });
                    if let Some((layer_id, _)) = self.project.ensure_active_cel_mut() {
                        self.active_stroke = Some(StrokeRecorder::begin(
                            layer_id,
                            self.project.active_frame,
                            &before_buf,
                        ));
                        self.is_drawing = true;
                        self.stroke_p0 = None;
                        self.stroke_p1 = None;
                    }
                }

                if self.is_drawing {
                    for screen_pos in samples {
                        let p2 = to_canvas(screen_pos);
                        match (self.stroke_p0, self.stroke_p1) {
                            (None, _) => {
                                let dirty = self.project.draw_stroke_segment(
                                    p2.x,
                                    p2.y,
                                    p2.x,
                                    p2.y,
                                    &self.brush,
                                    self.selection.as_ref(),
                                );
                                self.record_dirty(dirty);
                                self.stroke_p0 = Some(p2);
                            }
                            (Some(p0), None) => {
                                let mid = p0.lerp(p2, 0.5);
                                let dirty = self.project.draw_stroke_segment(
                                    p0.x,
                                    p0.y,
                                    mid.x,
                                    mid.y,
                                    &self.brush,
                                    self.selection.as_ref(),
                                );
                                self.record_dirty(dirty);
                                self.stroke_p1 = Some(p2);
                            }
                            (Some(p0), Some(p1)) => {
                                if p1.distance_sq(p2) < 0.25 {
                                    continue;
                                }
                                let a = p0.lerp(p1, 0.5);
                                let b = p1.lerp(p2, 0.5);
                                const SUBSTEPS: usize = 4;
                                let mut prev = a;
                                for step in 1..=SUBSTEPS {
                                    let t = step as f32 / SUBSTEPS as f32;
                                    let u = 1.0 - t;
                                    let pt = Pos2::new(
                                        u * u * a.x + 2.0 * u * t * p1.x + t * t * b.x,
                                        u * u * a.y + 2.0 * u * t * p1.y + t * t * b.y,
                                    );
                                    let dirty = self.project.draw_stroke_segment(
                                        prev.x,
                                        prev.y,
                                        pt.x,
                                        pt.y,
                                        &self.brush,
                                        self.selection.as_ref(),
                                    );
                                    self.record_dirty(dirty);
                                    prev = pt;
                                }
                                self.stroke_p0 = Some(p1);
                                self.stroke_p1 = Some(p2);
                            }
                        }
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
                {
                    let before_buf = self.project.active_cel_ref().cloned().unwrap_or_else(|| {
                        CanvasBuffer::new(self.project.width, self.project.height)
                    });
                    if let Some((layer_id, _)) = self.project.ensure_active_cel_mut() {
                        let mut rec =
                            StrokeRecorder::begin(layer_id, self.project.active_frame, &before_buf);
                        let dirty = self.project.draw_stroke_segment(
                            a.x,
                            a.y,
                            b.x,
                            b.y,
                            &self.brush,
                            self.selection.as_ref(),
                        );
                        rec.record_dirty(dirty);
                        if let Some(cel_after) = self.project.active_cel_ref()
                            && let Some(delta) = rec.finish(cel_after)
                        {
                            self.history.push(delta);
                        }
                        self.record_dirty(dirty);
                    }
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
                    if let Some(delta) = self.project.flood_fill_active_cel(
                        px,
                        py,
                        self.fg_color,
                        self.bucket_tolerance,
                        self.selection.as_ref(),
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

        if self.pending_dirty.is_some() || self.floating_transform.is_some() {
            self.sync_texture(&ctx);
        }
    }
}
