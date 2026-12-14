//! Desktop UI shell for `lelesketch` powered by `eframe` (`egui` + `wgpu`).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod audio_player;
mod color_wheel;
mod file_ui;
mod gift;
mod icons;
mod panels;
mod popup;
mod presence;
mod settings;
mod shortcuts;
mod theme;
mod updater;

use std::sync::Arc;
use std::time::{Duration, Instant};

use color_wheel::ColorWheelState;
use eframe::egui::{self, Color32, Pos2, Rect, Sense, Stroke, Vec2};
use icons::{IconKind, icon_button};
use lelesketch_core::{
    BrushMode, BrushPreset, BrushSettings, CanvasBuffer, DirtyRect, FloatingTransform,
    HistoryEntry, HistoryStack, Language, LayerMetaSnapshot, LayerTrack, PixelDelta, PressureMode,
    Project, Rgba, SelectionMask, StrokeRecorder, TextKey, decode_icon_rgba,
};
use settings::SettingsTab;
use shortcuts::{AppAction, LayoutConfig, PenConfig, ShortcutMap, UserConfig};
use theme::{
    ACCENT_BLUE, BG_CANVAS_SURROUND, BG_PANEL, BG_PANEL_DARK, BORDER_SUBTLE, TEXT_MUTED,
    TEXT_PRIMARY, apply_studio_theme, scrub_bar,
};

fn load_app_icon() -> Option<egui::IconData> {
    // Keep X11 _NET_WM_ICON well under Xorg's 256 KB baseline request limit (128x128x4 = 64 KB).
    let (rgba, width, height) = decode_icon_rgba(include_bytes!("../assets/icon.png"), 128).ok()?;
    Some(egui::IconData {
        rgba,
        width,
        height,
    })
}

fn main() -> eframe::Result<()> {
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([1360.0, 860.0])
        .with_min_inner_size([640.0, 440.0])
        .with_title("lelesketch");
    if let Some(icon) = load_app_icon() {
        viewport = viewport.with_icon(Arc::new(icon));
    }
    let options = eframe::NativeOptions {
        viewport,
        clipboard_shortcuts: false,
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
    Text,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TransformDragMode {
    Move,
    ScaleCorner(usize),
    Rotate,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum WorkRegion {
    #[default]
    Canvas,
    Layers,
    Timeline,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AudioClipDrag {
    MoveOffset(i32),
    TrimIn,
    TrimOut,
}

#[derive(Debug, Clone)]
pub(crate) enum PendingDiscardAction {
    NewProject,
    OpenProjectDialog,
    OpenProjectPath(std::path::PathBuf),
    CloseWindow,
}

#[derive(Debug, Clone)]
pub(crate) enum AppClipboard {
    Pixels {
        buf: CanvasBuffer,
        x: f32,
        y: f32,
    },
    Layer(LayerTrack),
    Frame {
        hold: u32,
        cels: Vec<(u64, CanvasBuffer)>,
    },
}

type BoundarySegment = ((u32, u32), (u32, u32));

pub(crate) struct LelesketchApp {
    pub(crate) project: Project,
    pub(crate) tool: ActiveTool,
    pub(crate) active_preset: Option<BrushPreset>,
    pub(crate) brush: BrushSettings,
    pub(crate) fg_color: Rgba,
    pub(crate) bg_color: Rgba,
    pub(crate) palette: Vec<Rgba>,
    pub(crate) bucket_tolerance: u8,
    pub(crate) color_wheel: ColorWheelState,
    pub(crate) language: Language,
    pub(crate) shortcuts: ShortcutMap,
    pub(crate) settings_open: bool,
    pub(crate) settings_tab: SettingsTab,
    pub(crate) shortcut_filter: String,
    pub(crate) rebinding_action: Option<AppAction>,
    pub(crate) is_playing: bool,
    pub(crate) playback_accumulator: f32,
    pub(crate) history: HistoryStack,
    pub(crate) active_stroke: Option<StrokeRecorder>,
    pub(crate) selection: Option<SelectionMask>,
    pub(crate) selection_segments: Vec<BoundarySegment>,
    rect_select_anchor: Option<Pos2>,
    rect_select_current: Option<Pos2>,
    lasso_points: Vec<Pos2>,
    pub(crate) clipboard: Option<AppClipboard>,
    pub(crate) floating_transform: Option<FloatingTransform>,
    transform_snapshot: Option<(u64, usize, CanvasBuffer)>,
    transform_drag: Option<(TransformDragMode, Pos2)>,
    pub(crate) xform_dirty: bool,
    xform_last_bounds: Option<DirtyRect>,
    xform_scratch: CanvasBuffer,
    ruler_anchor: Option<Pos2>,
    ruler_current: Option<Pos2>,
    pub(crate) quick_popup_pos: Option<Pos2>,
    pub(crate) text_anchor: Option<Pos2>,
    pub(crate) text_draft: String,
    pub(crate) text_font_size: f32,
    pub(crate) font_bytes: Vec<u8>,
    pub(crate) renaming_layer: Option<usize>,
    pub(crate) rename_buffer: String,
    pub(crate) timeline_scrubbing: bool,
    pub(crate) timeline_hold_drag: Option<(usize, f32, u32)>,
    pub(crate) timeline_reorder_drag: Option<usize>,
    pub(crate) last_region: WorkRegion,
    pub(crate) layers_panel_rect: Option<Rect>,
    pub(crate) timeline_panel_rect: Option<Rect>,
    pub(crate) canvas_viewport_rect: Option<Rect>,
    space_was_down: bool,
    space_pan_used: bool,
    canvas_texture: Option<egui::TextureHandle>,
    underlay_cache: Option<CanvasBuffer>,
    composite_cache: Option<CanvasBuffer>,
    full_rebuild_needed: bool,
    pending_dirty: Option<DirtyRect>,
    patch_rgba: Vec<u8>,
    pub(crate) is_drawing: bool,
    pub(crate) stroke_p0: Option<Pos2>,
    pub(crate) stroke_p1: Option<Pos2>,
    stabilizer_pos: Option<Pos2>,
    smoothed_pressure: f32,
    last_stylus_force: Option<f32>,
    last_sample_time: f64,
    last_sample_screen: Option<Pos2>,
    _presence: presence::DiscordPresence,
    zoom: f32,
    pan: Vec2,
    last_canvas_scale: f32,
    last_tex_nearest: bool,
    last_viewport_center: Pos2,
    last_base_scale: f32,
    scrub_zoom_anchor: Option<Pos2>,
    pub(crate) audio_player: audio_player::AudioPlaybackEngine,
    pub(crate) sound_panel_open: bool,
    pub(crate) audio_scrubbing: bool,
    pub(crate) audio_previewing: bool,
    pub(crate) audio_clip_drag: Option<(AudioClipDrag, f32, f64)>,
    pub(crate) new_project_open: bool,
    pub(crate) new_project_draft: file_ui::NewProjectDraft,
    pub(crate) export_dialog: file_ui::ExportDialogState,
    pub(crate) current_project_path: Option<std::path::PathBuf>,
    pub(crate) status_notice: Option<(String, bool)>,
    pub(crate) updater: updater::AppUpdater,
    pub(crate) pending_opacity_edit: Option<(u64, LayerMetaSnapshot)>,
    welcome_gift_seen: bool,
    gift_modal: gift::GiftModalState,
    base_usage_secs: u64,
    session_start: Instant,
    last_usage_save: Instant,
    pub(crate) layout: LayoutConfig,
    pub(crate) pen_test_trail: Vec<(Pos2, f32)>,
    pub(crate) pen_test_pressure: (f32, f32),
    pub(crate) has_unsaved_changes: bool,
    pub(crate) pending_discard_action: Option<PendingDiscardAction>,
    pub(crate) allow_close: bool,
    last_window_title: String,
}

impl LelesketchApp {
    fn new() -> Self {
        let cfg = UserConfig::load();
        let fg_color = Rgba::BLACK;
        let mut color_wheel = ColorWheelState::default();
        color_wheel.set_from_rgba(fg_color);
        let mut brush = BrushSettings::default();
        BrushPreset::InkPen.apply(&mut brush);
        cfg.pen.apply_to(&mut brush);
        brush.color = fg_color;

        let font_bytes = egui::FontDefinitions::default()
            .font_data
            .values()
            .next()
            .map(|d| (*d.font).as_ref().to_vec())
            .unwrap_or_default();

        let language = cfg.parsed_language();
        let mut project = Project::new(960, 540);
        if let Some(first) = project.layers.first_mut() {
            first.name = format!("{} 1", language.text(TextKey::LayerDefaultName));
        }

        Self {
            project,
            tool: ActiveTool::Brush,
            active_preset: Some(BrushPreset::InkPen),
            brush,
            fg_color,
            bg_color: Rgba::WHITE,
            palette: cfg.parsed_palette(),
            bucket_tolerance: 24,
            color_wheel,
            language,
            shortcuts: cfg.shortcuts,
            settings_open: false,
            settings_tab: SettingsTab::Shortcuts,
            shortcut_filter: String::new(),
            rebinding_action: None,
            is_playing: false,
            playback_accumulator: 0.0,
            history: HistoryStack::new(64),
            active_stroke: None,
            selection: None,
            selection_segments: Vec::new(),
            rect_select_anchor: None,
            rect_select_current: None,
            lasso_points: Vec::new(),
            clipboard: None,
            floating_transform: None,
            transform_snapshot: None,
            transform_drag: None,
            xform_dirty: false,
            xform_last_bounds: None,
            xform_scratch: CanvasBuffer::new(960, 540),
            ruler_anchor: None,
            ruler_current: None,
            quick_popup_pos: None,
            text_anchor: None,
            text_draft: String::new(),
            text_font_size: 32.0,
            font_bytes,
            renaming_layer: None,
            rename_buffer: String::new(),
            timeline_scrubbing: false,
            timeline_hold_drag: None,
            timeline_reorder_drag: None,
            last_region: WorkRegion::Canvas,
            layers_panel_rect: None,
            timeline_panel_rect: None,
            canvas_viewport_rect: None,
            space_was_down: false,
            space_pan_used: false,
            canvas_texture: None,
            underlay_cache: None,
            composite_cache: None,
            full_rebuild_needed: true,
            pending_dirty: None,
            patch_rgba: Vec::new(),
            is_drawing: false,
            stroke_p0: None,
            stroke_p1: None,
            stabilizer_pos: None,
            smoothed_pressure: 1.0,
            last_stylus_force: None,
            last_sample_time: 0.0,
            last_sample_screen: None,
            _presence: presence::DiscordPresence::start(),
            zoom: 1.0,
            pan: Vec2::ZERO,
            last_canvas_scale: 1.0,
            last_tex_nearest: false,
            last_viewport_center: Pos2::ZERO,
            last_base_scale: 1.0,
            scrub_zoom_anchor: None,
            audio_player: audio_player::AudioPlaybackEngine::new(),
            sound_panel_open: false,
            audio_scrubbing: true,
            audio_previewing: false,
            audio_clip_drag: None,
            new_project_open: false,
            new_project_draft: file_ui::NewProjectDraft::default(),
            export_dialog: file_ui::ExportDialogState::new(),
            current_project_path: None,
            status_notice: None,
            updater: updater::AppUpdater::new(),
            pending_opacity_edit: None,
            welcome_gift_seen: cfg.welcome_gift_seen,
            gift_modal: gift::GiftModalState::new(cfg.welcome_gift_seen),
            base_usage_secs: cfg.total_usage_secs,
            session_start: Instant::now(),
            last_usage_save: Instant::now(),
            layout: cfg.layout,
            pen_test_trail: Vec::new(),
            pen_test_pressure: (0.7, 0.7),
            has_unsaved_changes: false,
            pending_discard_action: None,
            allow_close: false,
            last_window_title: "lelesketch".to_owned(),
        }
    }

    pub(crate) fn mark_unsaved(&mut self) {
        self.has_unsaved_changes = true;
    }

    pub(crate) fn push_history(&mut self, entry: impl Into<HistoryEntry>) {
        self.history.push(entry);
        self.has_unsaved_changes = true;
    }

    pub(crate) fn run_or_confirm_discard(
        &mut self,
        ctx: &egui::Context,
        action: PendingDiscardAction,
    ) {
        if !self.has_unsaved_changes {
            self.execute_discard_action(ctx, action);
        } else {
            self.pending_discard_action = Some(action);
        }
    }

    pub(crate) fn execute_discard_action(
        &mut self,
        ctx: &egui::Context,
        action: PendingDiscardAction,
    ) {
        match action {
            PendingDiscardAction::NewProject => {
                self.new_project_open = true;
            }
            PendingDiscardAction::OpenProjectDialog => {
                self.open_project_dialog();
            }
            PendingDiscardAction::OpenProjectPath(path) => {
                self.load_project_from_path(&path);
            }
            PendingDiscardAction::CloseWindow => {
                self.save_config();
                self.allow_close = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    fn sync_window_title(&mut self, ctx: &egui::Context) {
        let project_name = self
            .current_project_path
            .as_ref()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str());
        let dirty = if self.has_unsaved_changes { "*" } else { "" };
        let title = match project_name {
            Some(name) => format!("{name}{dirty} — lelesketch"),
            None if self.has_unsaved_changes => "lelesketch*".to_owned(),
            None => "lelesketch".to_owned(),
        };
        if title != self.last_window_title {
            self.last_window_title = title.clone();
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title));
        }
    }

    pub(crate) fn session_elapsed_secs(&self) -> u64 {
        self.session_start.elapsed().as_secs()
    }

    pub(crate) fn total_usage_secs(&self) -> u64 {
        self.base_usage_secs
            .saturating_add(self.session_elapsed_secs())
    }

    pub(crate) fn save_config(&self) {
        let cfg = UserConfig {
            config_version: 2,
            language: match self.language {
                Language::En => "en".to_owned(),
                Language::PtBr => "pt-BR".to_owned(),
            },
            palette: self.palette.iter().map(|c| [c.r, c.g, c.b, c.a]).collect(),
            shortcuts: self.shortcuts.clone(),
            welcome_gift_seen: self.welcome_gift_seen,
            total_usage_secs: self.total_usage_secs(),
            layout: self.layout.clone(),
            pen: PenConfig::from_brush(&self.brush),
        };
        cfg.save();
    }

    pub(crate) fn add_current_color_to_palette(&mut self) {
        if !self.palette.contains(&self.fg_color) {
            self.palette.push(self.fg_color);
            self.save_config();
        }
    }

    fn apply_zoom_at(&mut self, new_zoom: f32, anchor_screen: Pos2) {
        let clamped = new_zoom.clamp(0.15, 24.0);
        let base = self.last_base_scale.max(0.1);
        let old_scale = base * self.zoom;
        let new_scale = base * clamped;
        let offset = anchor_screen - self.last_viewport_center;
        self.pan = offset - (offset - self.pan) * (new_scale / old_scale);
        self.zoom = clamped;
        let want_nearest = new_scale >= 2.0;
        if want_nearest != self.last_tex_nearest {
            self.last_tex_nearest = want_nearest;
            self.full_rebuild_needed = true;
        }
    }

    pub(crate) fn t(&self, key: TextKey) -> &'static str {
        self.language.text(key)
    }

    pub(crate) fn invalidate_full_canvas(&mut self) {
        self.full_rebuild_needed = true;
        self.pending_dirty = None;
        self.xform_dirty = false;
        self.xform_last_bounds = None;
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

    pub(crate) fn set_selection(&mut self, sel: Option<SelectionMask>) {
        self.selection_segments = sel
            .as_ref()
            .map(SelectionMask::boundary_segments)
            .unwrap_or_default();
        self.selection = sel;
    }

    pub(crate) fn clear_selection(&mut self) {
        self.selection = None;
        self.selection_segments.clear();
    }

    pub(crate) fn select_tool(&mut self, tool: ActiveTool) {
        if tool != ActiveTool::MoveTransform {
            self.commit_floating_transform();
        }
        if tool != ActiveTool::Text {
            self.text_anchor = None;
            self.text_draft.clear();
        }
        self.tool = tool;
        self.is_drawing = false;
        self.stroke_p0 = None;
        self.stroke_p1 = None;
        self.stabilizer_pos = None;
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
        self.selection_segments.clear();

        if let Some((layer_id, cel)) = self.project.ensure_active_cel_mut() {
            if !cel.has_ink() && before_buf.has_ink() {
                *cel = before_buf.clone();
            }
            if let Some(xform) = FloatingTransform::lift_from_buffer(cel, sel.as_ref()) {
                self.transform_snapshot = Some((layer_id, self.project.active_frame, before_buf));
                self.xform_dirty = true;
                self.xform_last_bounds = None;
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
        self.xform_dirty = false;
        self.xform_last_bounds = None;

        if let Some((layer_id, frame_idx, before_buf)) = snapshot
            && let Some(layer) = self.project.layers.iter_mut().find(|l| l.id == layer_id)
        {
            let cel = layer.ensure_cel_mut(frame_idx, self.project.width, self.project.height);
            xform.render_into(cel, 1.0);
            let rect = cel.full_rect();
            let before_rgba = before_buf.as_bytes().to_vec();
            let after_rgba = cel.as_bytes().to_vec();
            if before_rgba != after_rgba {
                self.push_history(PixelDelta {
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
        self.xform_dirty = false;
        self.xform_last_bounds = None;
        if let Some((layer_id, frame_idx, before_buf)) = self.transform_snapshot.take()
            && let Some(layer) = self.project.layers.iter_mut().find(|l| l.id == layer_id)
        {
            layer.cels.insert(frame_idx, before_buf);
        }
        self.invalidate_full_canvas();
    }

    fn delete_floating_transform(&mut self) {
        let Some(_) = self.floating_transform.take() else {
            return;
        };
        self.transform_drag = None;
        self.xform_dirty = false;
        self.xform_last_bounds = None;
        if let Some((layer_id, frame_idx, before_buf)) = self.transform_snapshot.take()
            && let Some(layer) = self.project.layers.iter().find(|l| l.id == layer_id)
            && let Some(cel) = layer.cels.get(&frame_idx)
        {
            let before_rgba = before_buf.as_bytes().to_vec();
            let after_rgba = cel.as_bytes().to_vec();
            if before_rgba != after_rgba {
                let rect = cel.full_rect();
                self.push_history(PixelDelta {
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

    pub(crate) fn copy_selection(&mut self) {
        if let Some(xform) = &self.floating_transform {
            self.clipboard = Some(AppClipboard::Pixels {
                buf: xform.content.clone(),
                x: xform.origin_x + xform.translate_x,
                y: xform.origin_y + xform.translate_y,
            });
            return;
        }
        let Some(cel) = self.project.active_cel_ref() else {
            return;
        };
        if let Some(sel) = &self.selection {
            if let Some((copied, ox, oy)) = sel.copy_tight_from(cel) {
                self.clipboard = Some(AppClipboard::Pixels {
                    buf: copied,
                    x: ox as f32,
                    y: oy as f32,
                });
            }
        } else if let Some(bounds) = cel.content_bounds() {
            let full_sel = SelectionMask::from_rect(
                bounds.x as i32,
                bounds.y as i32,
                (bounds.x + bounds.width - 1) as i32,
                (bounds.y + bounds.height - 1) as i32,
                self.project.width,
                self.project.height,
            );
            if let Some(sel) = full_sel
                && let Some((copied, ox, oy)) = sel.copy_tight_from(cel)
            {
                self.clipboard = Some(AppClipboard::Pixels {
                    buf: copied,
                    x: ox as f32,
                    y: oy as f32,
                });
            }
        }
    }

    pub(crate) fn cut_selection(&mut self) {
        self.copy_selection();
        if self.floating_transform.is_some() {
            self.delete_floating_transform();
        } else if self.selection.is_some() {
            self.delete_selection_pixels();
        } else if let Some(delta) = self.project.clear_active_cel() {
            self.push_history(delta);
            self.invalidate_full_canvas();
        }
    }

    fn delete_selection_pixels(&mut self) {
        if self.floating_transform.is_some() {
            self.delete_floating_transform();
            return;
        }
        let Some(sel) = self.selection.clone() else {
            return;
        };
        let frame_idx = self.project.active_frame;
        let before_buf = self
            .project
            .active_cel_ref()
            .cloned()
            .unwrap_or_else(|| CanvasBuffer::new(self.project.width, self.project.height));
        let Some((layer_id, cel)) = self.project.ensure_active_cel_mut() else {
            return;
        };
        if !cel.has_ink() && before_buf.has_ink() {
            *cel = before_buf.clone();
        }
        if let Some(rect) = sel.clear_on(cel) {
            let mut before_rgba = Vec::new();
            let mut after_rgba = Vec::new();
            before_buf.write_region_rgba(rect, &mut before_rgba);
            cel.write_region_rgba(rect, &mut after_rgba);
            self.push_history(PixelDelta {
                layer_id,
                frame_idx,
                rect,
                before_rgba,
                after_rgba,
            });
            self.invalidate_full_canvas();
        }
    }

    pub(crate) fn paste_clipboard(&mut self) {
        let Some(item) = self.clipboard.clone() else {
            return;
        };
        match item {
            AppClipboard::Pixels { buf, x, y } => {
                self.commit_floating_transform();
                self.clear_selection();
                let frame_idx = self.project.active_frame;
                let resolved =
                    self.project.active_cel_ref().cloned().unwrap_or_else(|| {
                        CanvasBuffer::new(self.project.width, self.project.height)
                    });
                if let Some((layer_id, cel)) = self.project.ensure_active_cel_mut() {
                    if !cel.has_ink() && resolved.has_ink() {
                        *cel = resolved;
                    }
                    self.transform_snapshot = Some((layer_id, frame_idx, cel.clone()));
                    self.floating_transform = Some(FloatingTransform::new(buf, x + 12.0, y + 12.0));
                    self.xform_dirty = true;
                    self.xform_last_bounds = None;
                    self.tool = ActiveTool::MoveTransform;
                    self.mark_unsaved();
                    self.invalidate_full_canvas();
                }
            }
            AppClipboard::Layer(layer) => {
                self.commit_floating_transform();
                let entry = self.project.paste_layer(layer);
                self.push_history(entry);
                self.invalidate_full_canvas();
            }
            AppClipboard::Frame { hold, cels } => {
                self.commit_floating_transform();
                let entry = self.project.paste_frame_snapshot(hold, &cels);
                self.push_history(entry);
                self.invalidate_full_canvas();
            }
        }
    }

    pub(crate) fn copy_active_layer(&mut self) {
        if let Some(layer) = self.project.active_layer_ref() {
            self.clipboard = Some(AppClipboard::Layer(layer.clone()));
        }
    }

    pub(crate) fn copy_active_frame(&mut self) {
        if let Some((hold, cels)) = self.project.copy_frame_snapshot() {
            self.clipboard = Some(AppClipboard::Frame { hold, cels });
        }
    }

    fn target_region(&self, ctx: &egui::Context) -> WorkRegion {
        if let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) {
            if self.layers_panel_rect.is_some_and(|r| r.contains(pos)) {
                return WorkRegion::Layers;
            }
            if self.timeline_panel_rect.is_some_and(|r| r.contains(pos)) {
                return WorkRegion::Timeline;
            }
            if self.canvas_viewport_rect.is_some_and(|r| r.contains(pos)) {
                return WorkRegion::Canvas;
            }
        }
        self.last_region
    }

    fn perform_context_copy(&mut self, ctx: &egui::Context) {
        match self.target_region(ctx) {
            WorkRegion::Layers => self.copy_active_layer(),
            WorkRegion::Timeline => self.copy_active_frame(),
            WorkRegion::Canvas => self.copy_selection(),
        }
    }

    fn perform_context_cut(&mut self, ctx: &egui::Context) {
        match self.target_region(ctx) {
            WorkRegion::Layers => {
                self.copy_active_layer();
                if self.project.layers.len() > 1 {
                    self.commit_floating_transform();
                    if let Some(entry) = self.project.delete_active_layer() {
                        self.push_history(entry);
                    }
                    self.invalidate_full_canvas();
                }
            }
            WorkRegion::Timeline => {
                self.copy_active_frame();
                if self.project.frame_count() > 1 {
                    self.commit_floating_transform();
                    self.is_playing = false;
                    if let Some(entry) = self.project.delete_active_frame() {
                        self.push_history(entry);
                    }
                    self.invalidate_full_canvas();
                }
            }
            WorkRegion::Canvas => self.cut_selection(),
        }
    }

    fn perform_context_delete(&mut self, ctx: &egui::Context) {
        match self.target_region(ctx) {
            WorkRegion::Layers => {
                if self.project.layers.len() > 1 {
                    self.commit_floating_transform();
                    if let Some(entry) = self.project.delete_active_layer() {
                        self.push_history(entry);
                    }
                    self.invalidate_full_canvas();
                }
            }
            WorkRegion::Timeline => {
                if self.project.frame_count() > 1 {
                    self.commit_floating_transform();
                    self.is_playing = false;
                    if let Some(entry) = self.project.delete_active_frame() {
                        self.push_history(entry);
                    }
                    self.invalidate_full_canvas();
                }
            }
            WorkRegion::Canvas => self.delete_selection_pixels(),
        }
    }

    fn perform_undo(&mut self) {
        self.cancel_floating_transform();
        if let Some(entry) = self.history.pop_undo()
            && self.project.apply_history_entry(&entry, true)
        {
            self.is_playing = false;
            self.mark_unsaved();
            self.invalidate_full_canvas();
        }
    }

    fn perform_redo(&mut self) {
        self.cancel_floating_transform();
        if let Some(entry) = self.history.pop_redo()
            && self.project.apply_history_entry(&entry, false)
        {
            self.is_playing = false;
            self.mark_unsaved();
            self.invalidate_full_canvas();
        }
    }

    fn finish_active_stroke(&mut self) {
        let pressure_brush = self.brush.with_pressure(self.smoothed_pressure);
        if let (Some(p0), Some(p1)) = (self.stroke_p0, self.stroke_p1) {
            let mid = p0.lerp(p1, 0.5);
            let dirty = self.project.draw_stroke_segment(
                mid.x,
                mid.y,
                p1.x,
                p1.y,
                &pressure_brush,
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
            self.push_history(delta);
        }
        self.is_drawing = false;
        self.stroke_p0 = None;
        self.stroke_p1 = None;
        self.stabilizer_pos = None;
        self.last_stylus_force = None;
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if self.rebinding_action.is_some() {
            return;
        }
        let text_editing =
            ctx.text_edit_focused() || self.text_anchor.is_some() || self.renaming_layer.is_some();
        if text_editing {
            // Since NativeOptions::clipboard_shortcuts is false, forward Copy/Cut for TextEdit widgets.
            ctx.input_mut(|i| {
                let cmd = i.modifiers.ctrl || i.modifiers.mac_cmd;
                if cmd && !i.modifiers.shift && !i.modifiers.alt && i.key_pressed(egui::Key::C) {
                    i.events.push(egui::Event::Copy);
                } else if cmd
                    && !i.modifiers.shift
                    && !i.modifiers.alt
                    && i.key_pressed(egui::Key::X)
                {
                    i.events.push(egui::Event::Cut);
                }
            });
            return;
        }

        let space_is_play_pause = self.shortcuts.is_plain_space(AppAction::PlayPause);
        let (
            enter_pressed,
            esc_pressed,
            space_down,
            space_pressed_clean,
            ctrl_y_pressed,
            file_cmd,
            arrow_nudge,
            actions,
        ) = ctx.input(|i| {
            let cmd = i.modifiers.ctrl || i.modifiers.mac_cmd;
            let ctrl_y = cmd
                && !i.modifiers.shift
                && !i.modifiers.alt
                && i.key_pressed(egui::Key::Y)
                && !self.shortcuts.has_binding(egui::Key::Y, true, false, false);
            let fcmd = if cmd && !i.modifiers.alt && i.key_pressed(egui::Key::S) {
                Some(if i.modifiers.shift { 2 } else { 1 })
            } else if cmd && !i.modifiers.shift && !i.modifiers.alt && i.key_pressed(egui::Key::O) {
                Some(3)
            } else if cmd && i.modifiers.shift && !i.modifiers.alt && i.key_pressed(egui::Key::E) {
                Some(4)
            } else {
                None
            };
            let mut dx = 0_i32;
            let mut dy = 0_i32;
            if i.key_pressed(egui::Key::ArrowLeft) {
                dx -= 1;
            }
            if i.key_pressed(egui::Key::ArrowRight) {
                dx += 1;
            }
            if i.key_pressed(egui::Key::ArrowUp) {
                dy -= 1;
            }
            if i.key_pressed(egui::Key::ArrowDown) {
                dy += 1;
            }
            let nudge = if dx != 0 || dy != 0 {
                Some((dx, dy, i.modifiers.shift, cmd || i.modifiers.alt))
            } else {
                None
            };
            (
                i.key_pressed(egui::Key::Enter),
                i.key_pressed(egui::Key::Escape),
                i.key_down(egui::Key::Space),
                i.key_pressed(egui::Key::Space) && i.modifiers.is_none(),
                ctrl_y,
                fcmd,
                nudge,
                self.shortcuts.triggered(i),
            )
        });

        // Prevent previously clicked buttons/toggles from intercepting Space or Enter.
        if (space_down || enter_pressed || !actions.is_empty())
            && let Some(id) = ctx.memory(|m| m.focused())
        {
            ctx.memory_mut(|m| m.surrender_focus(id));
        }

        if space_is_play_pause {
            if space_pressed_clean {
                self.space_was_down = true;
                self.space_pan_used = false;
            }
            if !space_down && self.space_was_down {
                self.space_was_down = false;
                if !self.space_pan_used {
                    self.execute_action(ctx, AppAction::PlayPause);
                }
            }
        }

        if enter_pressed && self.floating_transform.is_some() {
            self.commit_floating_transform();
            return;
        }
        if esc_pressed {
            if self.quick_popup_pos.is_some() {
                self.quick_popup_pos = None;
            } else if self.floating_transform.is_some() {
                self.cancel_floating_transform();
            } else if self.selection.is_some() {
                self.clear_selection();
            } else if self.settings_open {
                self.settings_open = false;
            }
            return;
        }

        if ctrl_y_pressed {
            self.perform_redo();
        }
        match file_cmd {
            Some(1) => {
                self.save_project_dialog(false);
            }
            Some(2) => {
                self.save_project_dialog(true);
            }
            Some(3) => self.run_or_confirm_discard(ctx, PendingDiscardAction::OpenProjectDialog),
            Some(4) => {
                self.export_dialog.ffmpeg_available = file_ui::is_ffmpeg_available();
                self.export_dialog.open = true;
            }
            _ => {}
        }

        for action in actions {
            if space_is_play_pause && action == AppAction::PlayPause {
                continue;
            }
            self.execute_action(ctx, action);
        }

        if let Some((dx, dy, shift, has_cmd_or_alt)) = arrow_nudge {
            if let Some(xform) = &mut self.floating_transform {
                let step = if shift { 10.0 } else { 1.0 };
                xform.translate_x += (dx as f32) * step;
                xform.translate_y += (dy as f32) * step;
                self.xform_dirty = true;
            } else if !has_cmd_or_alt && !shift {
                if dx < 0 {
                    self.execute_action(ctx, AppAction::PrevFrame);
                } else if dx > 0 {
                    self.execute_action(ctx, AppAction::NextFrame);
                }
            }
        }
    }

    fn execute_action(&mut self, ctx: &egui::Context, action: AppAction) {
        match action {
            AppAction::ToolBrush => self.select_tool(ActiveTool::Brush),
            AppAction::ToolEraser => {
                if self.tool == ActiveTool::Eraser {
                    self.select_tool(ActiveTool::Brush);
                } else {
                    self.select_tool(ActiveTool::Eraser);
                }
            }
            AppAction::ToolBucket => self.select_tool(ActiveTool::Bucket),
            AppAction::ToolRuler => self.select_tool(ActiveTool::Ruler),
            AppAction::ToolMoveTransform => self.select_tool(ActiveTool::MoveTransform),
            AppAction::ToolRectSelect => self.select_tool(ActiveTool::RectSelect),
            AppAction::ToolLassoSelect => self.select_tool(ActiveTool::LassoSelect),
            AppAction::ToolText => self.select_tool(ActiveTool::Text),
            AppAction::ToolEyedropper => self.select_tool(ActiveTool::Eyedropper),
            AppAction::BrushSizeDown => self.brush.size = (self.brush.size - 2.0).max(1.0),
            AppAction::BrushSizeUp => self.brush.size = (self.brush.size + 2.0).min(96.0),
            AppAction::SwapColors => self.swap_fg_bg(),
            AppAction::ToggleMirrorX => {
                self.project.symmetry.mirror_x = !self.project.symmetry.mirror_x;
            }
            AppAction::ToggleMirrorY => {
                self.project.symmetry.mirror_y = !self.project.symmetry.mirror_y;
            }
            AppAction::ToggleOnionSkin => {
                self.project.onion_skin.enabled = !self.project.onion_skin.enabled;
                self.invalidate_full_canvas();
            }
            AppAction::FitView => {
                self.zoom = 1.0;
                self.pan = Vec2::ZERO;
                self.last_tex_nearest = false;
                self.full_rebuild_needed = true;
            }
            AppAction::ZoomIn => self.apply_zoom_at(self.zoom * 1.25, self.last_viewport_center),
            AppAction::ZoomOut => self.apply_zoom_at(self.zoom * 0.8, self.last_viewport_center),
            AppAction::Undo => self.perform_undo(),
            AppAction::Redo => self.perform_redo(),
            AppAction::Copy => self.perform_context_copy(ctx),
            AppAction::Cut => self.perform_context_cut(ctx),
            AppAction::Paste => self.paste_clipboard(),
            AppAction::SelectAll => {
                let sel = SelectionMask::from_rect(
                    0,
                    0,
                    self.project.width as i32 - 1,
                    self.project.height as i32 - 1,
                    self.project.width,
                    self.project.height,
                );
                self.set_selection(sel);
            }
            AppAction::Deselect => self.clear_selection(),
            AppAction::DeleteSelection => self.perform_context_delete(ctx),
            AppAction::ClearCel => {
                if self.floating_transform.is_some() {
                    self.delete_floating_transform();
                } else if self.selection.is_some() {
                    self.delete_selection_pixels();
                } else if let Some(delta) = self.project.clear_active_cel() {
                    self.push_history(delta);
                    self.invalidate_full_canvas();
                }
            }
            AppAction::FlipHorizontal => {
                if let Some(delta) = self.project.flip_active_cel(true) {
                    self.push_history(delta);
                    self.invalidate_full_canvas();
                }
            }
            AppAction::FlipVertical => {
                if let Some(delta) = self.project.flip_active_cel(false) {
                    self.push_history(delta);
                    self.invalidate_full_canvas();
                }
            }
            AppAction::PlayPause => self.toggle_playback(),
            AppAction::PrevFrame => {
                self.commit_floating_transform();
                self.is_playing = false;
                self.stop_audio_playback();
                self.project.step_prev_frame();
                self.scrub_audio_at_frame(self.project.active_frame);
                self.invalidate_full_canvas();
            }
            AppAction::NextFrame => {
                self.commit_floating_transform();
                self.is_playing = false;
                self.stop_audio_playback();
                self.project.step_next_frame();
                self.scrub_audio_at_frame(self.project.active_frame);
                self.invalidate_full_canvas();
            }
            AppAction::AddFrame => {
                self.commit_floating_transform();
                self.is_playing = false;
                self.audio_player.stop();
                let entry = self.project.add_frame_after_active();
                self.push_history(entry);
                self.invalidate_full_canvas();
            }
            AppAction::NewKeyframe => {
                self.commit_floating_transform();
                self.is_playing = false;
                self.audio_player.stop();
                if let Some(entry) = self.project.insert_blank_keyframe() {
                    self.push_history(entry);
                }
                self.invalidate_full_canvas();
            }
            AppAction::DuplicateFrame => {
                self.commit_floating_transform();
                self.is_playing = false;
                self.audio_player.stop();
                let entry = self.project.duplicate_active_frame();
                self.push_history(entry);
                self.invalidate_full_canvas();
            }
        }
    }

    pub(crate) fn stop_audio_playback(&mut self) {
        self.audio_previewing = false;
        self.audio_player.stop();
    }

    pub(crate) fn toggle_audio_preview(&mut self) {
        if self.audio_previewing {
            self.stop_audio_playback();
            return;
        }
        if let Some(audio) = &self.project.audio {
            let start_secs =
                f64::from(self.project.frame_start_exposure(self.project.active_frame))
                    / f64::from(self.project.fps.max(1.0));
            self.audio_player
                .start_at(audio, start_secs, self.project.fps);
            self.audio_previewing = self.audio_player.is_active();
        }
    }

    pub(crate) fn scrub_audio_at_frame(&mut self, frame_idx: usize) {
        if !self.audio_scrubbing || self.is_playing {
            return;
        }
        if let Some(audio) = &self.project.audio {
            self.audio_previewing = false;
            let t_secs = f64::from(self.project.frame_start_exposure(frame_idx))
                / f64::from(self.project.fps.max(1.0));
            self.audio_player
                .play_scrub_grain(audio, t_secs, self.project.fps);
        }
    }

    fn handle_dropped_files(&mut self, ctx: &egui::Context) {
        let dropped = ctx.input(|i| i.raw.dropped_files.clone());
        for item in dropped {
            let path = item.path();
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .map(str::to_lowercase)
                .unwrap_or_default();
            match ext.as_str() {
                "lele" => self.run_or_confirm_discard(
                    ctx,
                    PendingDiscardAction::OpenProjectPath(path.to_path_buf()),
                ),
                "wav" | "mp3" | "ogg" | "flac" => self.load_audio_from_path(path),
                "png" | "jpg" | "jpeg" | "webp" | "gif" => self.load_image_from_path(path),
                _ => {}
            }
        }
    }

    pub(crate) fn toggle_playback(&mut self) {
        self.commit_floating_transform();
        self.is_playing = !self.is_playing;
        self.is_drawing = false;
        self.stroke_p0 = None;
        self.stroke_p1 = None;
        self.playback_accumulator = 0.0;
        self.audio_previewing = false;
        if self.is_playing {
            if let Some(audio) = &self.project.audio {
                let start_secs =
                    f64::from(self.project.frame_start_exposure(self.project.active_frame))
                        / f64::from(self.project.fps.max(1.0));
                self.audio_player
                    .start_at(audio, start_secs, self.project.fps);
            }
        } else {
            self.audio_player.stop();
        }
        self.invalidate_full_canvas();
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
            let at_last = self.project.active_frame + 1 >= self.project.frame_count();
            if at_last && !self.project.loop_enabled {
                self.is_playing = false;
                self.audio_player.stop();
                self.invalidate_full_canvas();
                return;
            }
            self.project.step_next_frame();
            if self.project.active_frame == 0
                && let Some(audio) = &self.project.audio
            {
                self.audio_player.start_at(audio, 0.0, self.project.fps);
            }
            self.invalidate_full_canvas();
        }
        ctx.request_repaint();
    }

    fn sync_texture(&mut self, ctx: &egui::Context) {
        let tex_opts = if self.last_tex_nearest {
            egui::TextureOptions::NEAREST
        } else {
            egui::TextureOptions::LINEAR
        };
        let w = self.project.width;
        let h = self.project.height;
        if self.xform_scratch.width() != w || self.xform_scratch.height() != h {
            self.xform_scratch = CanvasBuffer::new(w, h);
        }

        if self.full_rebuild_needed || self.canvas_texture.is_none() {
            let underlay = self
                .project
                .render_underlay(!self.is_playing && self.layout.animation_enabled);
            let mut composite = underlay.clone();
            for (offset, layer) in self
                .project
                .layers
                .iter()
                .skip(self.project.active_layer)
                .enumerate()
            {
                if !layer.visible {
                    continue;
                }
                if offset == 0
                    && let Some(xform) = &self.floating_transform
                {
                    if let Some((_, cel)) = layer.resolved_cel(self.project.active_frame) {
                        self.xform_scratch.copy_region_from(cel, cel.full_rect());
                    } else {
                        self.xform_scratch
                            .clear_region(self.xform_scratch.full_rect());
                    }
                    self.xform_last_bounds = xform.render_into(&mut self.xform_scratch, 1.0);
                    composite.composite_over_with_mode(
                        &self.xform_scratch,
                        layer.opacity,
                        None,
                        layer.blend_mode,
                    );
                } else if let Some((_, cel)) = layer.resolved_cel(self.project.active_frame) {
                    composite.composite_over_with_mode(cel, layer.opacity, None, layer.blend_mode);
                }
            }

            let image = egui::ColorImage::from_rgba_unmultiplied(
                [composite.width() as usize, composite.height() as usize],
                composite.as_bytes(),
            );
            match &mut self.canvas_texture {
                Some(tex) => tex.set(image, tex_opts),
                None => {
                    self.canvas_texture =
                        Some(ctx.load_texture("canvas_composite", image, tex_opts));
                }
            }
            self.underlay_cache = Some(underlay);
            self.composite_cache = Some(composite);
            self.full_rebuild_needed = false;
            self.pending_dirty = None;
            self.xform_dirty = false;
            return;
        }

        if self.xform_dirty {
            self.xform_dirty = false;
            if let (Some(xform), Some(underlay), Some(composite), Some(tex)) = (
                &self.floating_transform,
                &self.underlay_cache,
                &mut self.composite_cache,
                &mut self.canvas_texture,
            ) {
                let new_bounds = xform.world_bounds(w, h);
                let dirty = match (self.xform_last_bounds.take(), new_bounds) {
                    (Some(a), Some(b)) => Some(a.union(b)),
                    (a, b) => a.or(b),
                };
                self.xform_last_bounds = new_bounds;
                if let Some(dirty) = dirty {
                    if let Some((_, clean_cel)) = self
                        .project
                        .layers
                        .get(self.project.active_layer)
                        .and_then(|l| l.resolved_cel(self.project.active_frame))
                    {
                        self.xform_scratch.copy_region_from(clean_cel, dirty);
                    } else {
                        self.xform_scratch.clear_region(dirty);
                    }
                    xform.render_into(&mut self.xform_scratch, 1.0);
                    self.project.recomposite_region_with_active_override(
                        underlay,
                        composite,
                        dirty,
                        &self.xform_scratch,
                    );
                    composite.write_region_rgba(dirty, &mut self.patch_rgba);
                    let patch = egui::ColorImage::from_rgba_unmultiplied(
                        [dirty.width as usize, dirty.height as usize],
                        &self.patch_rgba,
                    );
                    tex.set_partial([dirty.x as usize, dirty.y as usize], patch, tex_opts);
                }
            } else {
                self.invalidate_full_canvas();
            }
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
                tex.set_partial([dirty.x as usize, dirty.y as usize], patch, tex_opts);
            } else {
                self.invalidate_full_canvas();
            }
        }
    }

    pub(crate) fn record_dirty(&mut self, rect: Option<DirtyRect>) {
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
                    let version_tip = format!(
                        "{} v{}\n{}",
                        self.t(TextKey::AppTitle),
                        env!("CARGO_PKG_VERSION"),
                        updater::REPO_URL
                    );
                    let title_resp = ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new(self.t(TextKey::AppTitle))
                                    .strong()
                                    .size(13.0)
                                    .color(TEXT_PRIMARY),
                            )
                            .frame(false),
                        )
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .on_hover_text(version_tip);
                    if title_resp.clicked() {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(updater::REPO_URL));
                    }
                    if self.gift_modal.is_available()
                        && ui
                            .add(
                                egui::Button::new(
                                    egui::RichText::new("♥")
                                        .size(12.5)
                                        .color(Color32::from_rgb(225, 118, 156)),
                                )
                                .frame(false),
                            )
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .on_hover_text("Reler cartinha")
                            .clicked()
                    {
                        self.gift_modal.reopen();
                    }
                    ui.separator();
                    self.render_file_menu(ui);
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
                        self.push_history(delta);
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
                                    self.xform_dirty = true;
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
                                    self.xform_dirty = true;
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
                                    self.push_history(delta);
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
                                    self.push_history(delta);
                                    self.invalidate_full_canvas();
                                }
                            }
                        }
                        ActiveTool::RectSelect | ActiveTool::LassoSelect => {
                            let has_sel = self.selection.is_some();
                            if ui
                                .add(
                                    egui::Button::new(self.t(TextKey::SelectAll))
                                        .min_size(Vec2::new(0.0, 22.0)),
                                )
                                .clicked()
                            {
                                let sel = SelectionMask::from_rect(
                                    0,
                                    0,
                                    self.project.width as i32 - 1,
                                    self.project.height as i32 - 1,
                                    self.project.width,
                                    self.project.height,
                                );
                                self.set_selection(sel);
                            }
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
                                self.clear_selection();
                            }
                        }
                        ActiveTool::Brush | ActiveTool::Eraser | ActiveTool::Ruler => {
                            let mut op_pct = self.brush.opacity * 100.0;
                            let op_txt = format!("{:.0}%", op_pct);
                            if scrub_bar(
                                ui,
                                Vec2::new(112.0, 22.0),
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
                                Vec2::new(108.0, 22.0),
                                self.t(TextKey::BrushSize),
                                &size_txt,
                                &mut self.brush.size,
                                1.0..=96.0,
                            );

                            let mut stab_pct = self.brush.smoothing * 100.0;
                            let stab_txt = format!("{:.0}%", stab_pct);
                            if scrub_bar(
                                ui,
                                Vec2::new(112.0, 22.0),
                                self.t(TextKey::Stabilizer),
                                &stab_txt,
                                &mut stab_pct,
                                0.0..=90.0,
                            ) {
                                self.brush.smoothing = (stab_pct / 100.0).clamp(0.0, 0.9);
                            }

                            ui.separator();
                            let p_txt = self.language.pressure_mode(self.brush.pressure_mode);
                            let mut pen_changed = false;
                            egui::ComboBox::from_id_salt("pressure_mode_combo")
                                .width(106.0)
                                .selected_text(p_txt)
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
                                            pen_changed = true;
                                        }
                                    }
                                });
                            if self.brush.pressure_mode != PressureMode::Off {
                                let p_size_txt = self.t(TextKey::PressureSize);
                                let p_op_txt = self.t(TextKey::PressureOpacity);
                                pen_changed |= ui
                                    .toggle_value(&mut self.brush.pressure_size, p_size_txt)
                                    .changed();
                                pen_changed |= ui
                                    .toggle_value(&mut self.brush.pressure_opacity, p_op_txt)
                                    .changed();
                            }
                            if ui
                                .small_button("…")
                                .on_hover_text(self.t(TextKey::PenTab))
                                .clicked()
                            {
                                self.settings_tab = SettingsTab::Pen;
                                self.settings_open = true;
                            }
                            if pen_changed {
                                self.save_config();
                            }
                            let pix_label = self.t(TextKey::PixelatedShort);
                            let pix_tip = self.t(TextKey::PixelatedTooltip);
                            ui.toggle_value(&mut self.brush.pixelated, pix_label)
                                .on_hover_text(pix_tip);
                        }
                        ActiveTool::Bucket => {
                            let mut tol = f32::from(self.bucket_tolerance);
                            let tol_txt = format!("{:.0}", tol);
                            if scrub_bar(
                                ui,
                                Vec2::new(150.0, 22.0),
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
                        ActiveTool::Text => {
                            let font_txt = format!("{:.0} px", self.text_font_size);
                            scrub_bar(
                                ui,
                                Vec2::new(130.0, 22.0),
                                self.t(TextKey::FontSize),
                                &font_txt,
                                &mut self.text_font_size,
                                10.0..=160.0,
                            );
                        }
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let settings_tip = self.t(TextKey::Settings);
                        if icon_button(
                            ui,
                            IconKind::Settings,
                            22.0,
                            self.settings_open,
                            true,
                            settings_tip,
                        )
                        .clicked()
                        {
                            self.settings_open = !self.settings_open;
                        }

                        if let updater::UpdateStatus::Available { tag, .. }
                        | updater::UpdateStatus::ReadyToRestart { tag, .. } =
                            self.updater.snapshot()
                            && ui
                                .add(
                                    egui::Button::new(
                                        egui::RichText::new(format!("↑ {tag}"))
                                            .size(11.0)
                                            .color(Color32::WHITE),
                                    )
                                    .fill(ACCENT_BLUE)
                                    .min_size(Vec2::new(0.0, 22.0)),
                                )
                                .on_hover_text(self.t(TextKey::UpdateAvailable))
                                .clicked()
                        {
                            self.settings_tab = SettingsTab::General;
                            self.settings_open = true;
                        }

                        if ui
                            .add(
                                egui::Button::new(self.language.code())
                                    .min_size(Vec2::new(46.0, 22.0)),
                            )
                            .clicked()
                        {
                            self.language = self.language.toggle();
                            self.save_config();
                        }
                        ui.label(
                            egui::RichText::new(self.t(TextKey::Language))
                                .size(11.5)
                                .color(TEXT_MUTED),
                        );

                        ui.separator();
                        let mut layout_changed = false;
                        let layout_lbl = self.t(TextKey::LayoutMenu);
                        let anim_lbl = self.t(TextKey::AnimationTools);
                        let tool_lbl = self.t(TextKey::ShowToolDock);
                        let right_lbl = self.t(TextKey::ShowRightDock);
                        let color_lbl = self.t(TextKey::ShowColorPanel);
                        let layers_lbl = self.t(TextKey::ShowLayersPanel);
                        let presets_lbl = self.t(TextKey::ShowPresetsPanel);
                        let status_lbl = self.t(TextKey::ShowStatusBar);
                        let reset_layout_lbl = self.t(TextKey::ResetLayout);
                        ui.menu_button(layout_lbl, |ui| {
                            if ui
                                .checkbox(&mut self.layout.animation_enabled, anim_lbl)
                                .changed()
                            {
                                if !self.layout.animation_enabled {
                                    self.is_playing = false;
                                    self.stop_audio_playback();
                                }
                                self.invalidate_full_canvas();
                                layout_changed = true;
                            }
                            ui.separator();
                            layout_changed |= ui
                                .checkbox(&mut self.layout.show_tool_dock, tool_lbl)
                                .changed();
                            layout_changed |= ui
                                .checkbox(&mut self.layout.show_right_dock, right_lbl)
                                .changed();
                            if self.layout.show_right_dock {
                                layout_changed |= ui
                                    .checkbox(&mut self.layout.show_color_panel, color_lbl)
                                    .changed();
                                layout_changed |= ui
                                    .checkbox(&mut self.layout.show_layers_panel, layers_lbl)
                                    .changed();
                                layout_changed |= ui
                                    .checkbox(&mut self.layout.show_presets_panel, presets_lbl)
                                    .changed();
                            }
                            layout_changed |= ui
                                .checkbox(&mut self.layout.show_status_bar, status_lbl)
                                .changed();
                            ui.separator();
                            if ui.button(reset_layout_lbl).clicked() {
                                self.layout = LayoutConfig::default();
                                self.invalidate_full_canvas();
                                layout_changed = true;
                                ui.close();
                            }
                        });
                        if layout_changed {
                            self.save_config();
                        }

                        ui.separator();
                        let fit_tip = self.t(TextKey::ResetView);
                        if icon_button(ui, IconKind::FitView, 22.0, false, true, fit_tip).clicked()
                        {
                            self.zoom = 1.0;
                            self.pan = Vec2::ZERO;
                            self.last_tex_nearest = false;
                            self.full_rebuild_needed = true;
                        }

                        if self.layout.animation_enabled {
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
                        }

                        let my_tip = self.t(TextKey::MirrorY);
                        if icon_button(
                            ui,
                            IconKind::MirrorY,
                            22.0,
                            self.project.symmetry.mirror_y,
                            true,
                            my_tip,
                        )
                        .clicked()
                        {
                            self.project.symmetry.mirror_y = !self.project.symmetry.mirror_y;
                        }

                        let mx_tip = self.t(TextKey::MirrorX);
                        if icon_button(
                            ui,
                            IconKind::MirrorX,
                            22.0,
                            self.project.symmetry.mirror_x,
                            true,
                            mx_tip,
                        )
                        .clicked()
                        {
                            self.project.symmetry.mirror_x = !self.project.symmetry.mirror_x;
                        }
                    });
                });
            });
    }

    fn render_tool_dock(&mut self, ui: &mut egui::Ui) {
        if !self.layout.show_tool_dock {
            return;
        }
        let dock_w = self.layout.tool_dock_width.clamp(42.0, 110.0);
        egui::Panel::left("tool_dock")
            .resizable(false)
            .exact_size(dock_w)
            .frame(
                egui::Frame::NONE
                    .fill(BG_PANEL)
                    .inner_margin(egui::Margin::same(0))
                    .stroke(Stroke::new(1.0, BORDER_SUBTLE)),
            )
            .show(ui, |ui| {
                egui::Panel::right("tool_dock_resize_grip")
                    .resizable(false)
                    .exact_size(4.0)
                    .frame(egui::Frame::NONE)
                    .show(ui, |ui| {
                        let (grip_rect, grip_resp) = ui.allocate_exact_size(
                            Vec2::new(4.0, ui.available_height().max(24.0)),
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
                            self.layout.tool_dock_width = (self.layout.tool_dock_width
                                + grip_resp.drag_delta().x)
                                .clamp(42.0, 110.0);
                        }
                        if grip_resp.drag_stopped() {
                            self.save_config();
                        }
                    });
                egui::Frame::NONE
                    .inner_margin(egui::Margin::symmetric(3, 8))
                    .show(ui, |ui| {
                        ui.vertical_centered(|ui| {
                            let tools = [
                                (
                                    ActiveTool::MoveTransform,
                                    IconKind::Move,
                                    TextKey::MoveTransform,
                                    "V / Ctrl+T",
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
                                (
                                    ActiveTool::Bucket,
                                    IconKind::Bucket,
                                    TextKey::Bucket,
                                    "F / G",
                                ),
                                (ActiveTool::Ruler, IconKind::Ruler, TextKey::Ruler, "L"),
                                (ActiveTool::Text, IconKind::Text, TextKey::TextTool, "T"),
                                (
                                    ActiveTool::Eyedropper,
                                    IconKind::Eyedropper,
                                    TextKey::Eyedropper,
                                    "I / Alt",
                                ),
                            ];
                            for (idx, (tool, icon, label_key, key_hint)) in tools.iter().enumerate()
                            {
                                if idx == 3 {
                                    ui.separator();
                                }
                                let tip = format!("{} ({key_hint})", self.t(*label_key));
                                if icon_button(ui, *icon, 32.0, self.tool == *tool, true, &tip)
                                    .clicked()
                                {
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
                                let fg_rect =
                                    Rect::from_min_size(swatch_rect.min, Vec2::splat(22.0));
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
            });
    }

    fn render_status_bar(&mut self, ui: &mut egui::Ui) {
        if !self.layout.show_status_bar {
            return;
        }
        egui::Panel::bottom("status_bar")
            .default_size(24.0)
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
                        ActiveTool::Text => self.t(TextKey::TextTool),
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
                    if self.layout.animation_enabled {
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
                    }
                    if let Some(path) = &self.current_project_path
                        && let Some(name) = path.file_name().and_then(|n| n.to_str())
                    {
                        ui.separator();
                        let dirty = if self.has_unsaved_changes { "*" } else { "" };
                        ui.label(
                            egui::RichText::new(format!("{name}{dirty}"))
                                .size(11.0)
                                .color(TEXT_PRIMARY),
                        );
                    } else if self.has_unsaved_changes {
                        ui.separator();
                        ui.label(egui::RichText::new("*").size(11.0).color(ACCENT_BLUE));
                    }
                    if let Some((msg, is_err)) = self.status_notice.clone() {
                        ui.separator();
                        let col = if is_err {
                            Color32::from_rgb(235, 110, 110)
                        } else {
                            ACCENT_BLUE
                        };
                        if ui
                            .add(
                                egui::Button::new(egui::RichText::new(msg).size(11.0).color(col))
                                    .frame(false),
                            )
                            .clicked()
                        {
                            self.status_notice = None;
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button(self.t(TextKey::ResetView)).clicked() {
                            self.zoom = 1.0;
                            self.pan = Vec2::ZERO;
                            self.last_tex_nearest = false;
                            self.full_rebuild_needed = true;
                        }
                        if ui.small_button("+").clicked() {
                            self.apply_zoom_at(self.zoom * 1.25, self.last_viewport_center);
                        }
                        ui.label(
                            egui::RichText::new(format!("{:.0}%", self.zoom * 100.0))
                                .monospace()
                                .size(11.0)
                                .color(TEXT_PRIMARY),
                        );
                        if ui.small_button("−").clicked() {
                            self.apply_zoom_at(self.zoom * 0.8, self.last_viewport_center);
                        }
                    });
                });
            });
    }

    fn render_canvas_viewport(&mut self, ui: &mut egui::Ui) {
        let mut text_popover_geom: Option<(Rect, f32)> = None;

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(BG_CANVAS_SURROUND))
            .show(ui, |ui| {
                let available = ui.available_size();
                let (viewport_rect, response) =
                    ui.allocate_exact_size(available, Sense::click_and_drag());
                ui.painter()
                    .rect_filled(viewport_rect, 0.0, BG_CANVAS_SURROUND);

                let canvas_w = self.project.width as f32;
                let canvas_h = self.project.height as f32;
                let base_scale = ((available.x - 48.0) / canvas_w)
                    .min((available.y - 48.0) / canvas_h)
                    .max(0.1);
                self.last_base_scale = base_scale;
                self.last_viewport_center = viewport_rect.center();
                self.canvas_viewport_rect = Some(viewport_rect);
                if response.clicked() || response.drag_started() || response.secondary_clicked() {
                    self.last_region = WorkRegion::Canvas;
                }

                let (ctrl_held, space_held, scroll_y) = ui.input(|i| {
                    (
                        i.modifiers.ctrl || i.modifiers.mac_cmd,
                        i.key_down(egui::Key::Space),
                        i.smooth_scroll_delta.y,
                    )
                });

                // Cursor-anchored scroll zoom
                if response.hovered() && scroll_y.abs() > 0.01 {
                    let anchor = response.hover_pos().unwrap_or(viewport_rect.center());
                    let factor = 1.003_f32.powf(scroll_y).clamp(0.7, 1.4);
                    self.apply_zoom_at(self.zoom * factor, anchor);
                }

                // Krita-style Ctrl + Middle-Drag / Ctrl + Space + Drag scrub zoom anchored at drag start
                let scrub_zooming = ctrl_held
                    && (response.dragged_by(egui::PointerButton::Middle)
                        || (space_held && response.dragged_by(egui::PointerButton::Primary)));
                if scrub_zooming {
                    if space_held {
                        self.space_pan_used = true;
                    }
                    let anchor = *self.scrub_zoom_anchor.get_or_insert_with(|| {
                        response
                            .interact_pointer_pos()
                            .unwrap_or(viewport_rect.center())
                    });
                    let dy = response.drag_delta().y;
                    if dy.abs() > 0.01 {
                        let factor = 1.007_f32.powf(-dy).clamp(0.75, 1.35);
                        self.apply_zoom_at(self.zoom * factor, anchor);
                    }
                } else {
                    self.scrub_zoom_anchor = None;
                    if response.dragged_by(egui::PointerButton::Middle)
                        || (space_held && response.dragged_by(egui::PointerButton::Primary))
                    {
                        if space_held {
                            self.space_pan_used = true;
                        }
                        self.pan += response.drag_delta();
                    }
                }

                // Softly keep canvas reachable inside viewport
                let scale = base_scale * self.zoom;
                self.last_canvas_scale = scale;
                let max_pan_x = canvas_w * scale * 0.55 + available.x * 0.4;
                let max_pan_y = canvas_h * scale * 0.55 + available.y * 0.4;
                self.pan.x = self.pan.x.clamp(-max_pan_x, max_pan_x);
                self.pan.y = self.pan.y.clamp(-max_pan_y, max_pan_y);

                let draw_size = Vec2::new(canvas_w * scale, canvas_h * scale);
                let canvas_rect =
                    Rect::from_center_size(viewport_rect.center() + self.pan, draw_size);
                text_popover_geom = Some((canvas_rect, scale));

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

                // Right-click opens Krita-style Quick Pop-Up Palette
                if response.secondary_clicked()
                    && let Some(pos) = response.interact_pointer_pos()
                {
                    self.quick_popup_pos = Some(pos);
                }

                if !space_held && self.quick_popup_pos.is_none() {
                    self.handle_canvas_tool_input(ui, &response, canvas_rect, scale);
                }

                // Symmetry guide axes
                if self.project.symmetry.mirror_x {
                    let mid_x = canvas_rect.center().x;
                    ui.painter().add(egui::Shape::dashed_line(
                        &[
                            Pos2::new(mid_x, canvas_rect.top()),
                            Pos2::new(mid_x, canvas_rect.bottom()),
                        ],
                        Stroke::new(1.0, Color32::from_rgba_unmultiplied(61, 174, 233, 130)),
                        6.0,
                        4.0,
                    ));
                }
                if self.project.symmetry.mirror_y {
                    let mid_y = canvas_rect.center().y;
                    ui.painter().add(egui::Shape::dashed_line(
                        &[
                            Pos2::new(canvas_rect.left(), mid_y),
                            Pos2::new(canvas_rect.right(), mid_y),
                        ],
                        Stroke::new(1.0, Color32::from_rgba_unmultiplied(61, 174, 233, 130)),
                        6.0,
                        4.0,
                    ));
                }

                // Animated Marching Ants selection outline
                if !self.selection_segments.is_empty() {
                    let phase = (ui.input(|i| i.time) * 28.0) as f32;
                    paint_marching_ants(ui.painter(), &self.selection_segments, &to_screen, phase);
                    ui.ctx().request_repaint_after(Duration::from_millis(80));
                }

                // Live marquee / lasso preview while dragging
                if let (Some(a), Some(b)) = (self.rect_select_anchor, self.rect_select_current) {
                    let r = Rect::from_two_pos(to_screen(a), to_screen(b));
                    ui.painter().rect_filled(
                        r,
                        0.0,
                        Color32::from_rgba_unmultiplied(61, 174, 233, 28),
                    );
                    ui.painter().rect_stroke(
                        r,
                        0.0,
                        Stroke::new(1.0, ACCENT_BLUE),
                        egui::StrokeKind::Outside,
                    );
                }
                if self.lasso_points.len() >= 2 {
                    let pts: Vec<Pos2> = self.lasso_points.iter().map(|&p| to_screen(p)).collect();
                    ui.painter()
                        .add(egui::Shape::line(pts, Stroke::new(1.2, Color32::BLACK)));
                    let pts2: Vec<Pos2> = self.lasso_points.iter().map(|&p| to_screen(p)).collect();
                    ui.painter().add(egui::Shape::dashed_line(
                        &pts2,
                        Stroke::new(1.2, Color32::WHITE),
                        5.0,
                        4.0,
                    ));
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

        if let Some((canvas_rect, scale)) = text_popover_geom {
            self.render_text_popover(ui.ctx(), canvas_rect, scale);
        }
        self.render_canvas_popup(ui.ctx());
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

        let (primary_down, picker_held, now, samples, released) = ui.input(|i| {
            let down = i.pointer.primary_down();
            let picker = i.modifiers.ctrl || i.modifiers.mac_cmd || i.modifiers.alt;
            let now = i.time;
            let mut released = i.pointer.primary_released();
            let mut points: Vec<(Pos2, Option<f32>)> = Vec::new();
            for event in &i.raw.events {
                match event {
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        ..
                    } => points.push((*pos, None)),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed: false,
                        ..
                    } => {
                        points.push((*pos, None));
                        released = true;
                    }
                    egui::Event::PointerMoved(pos) => points.push((*pos, None)),
                    egui::Event::Touch {
                        pos, force, phase, ..
                    } => {
                        if matches!(phase, egui::TouchPhase::End | egui::TouchPhase::Cancel) {
                            released = true;
                        }
                        points.push((*pos, *force));
                    }
                    _ => {}
                }
            }
            if points.is_empty()
                && let Some(pos) = i.pointer.interact_pos()
            {
                points.push((pos, None));
            }
            (down, picker, now, points, released)
        });

        let pressed_inside = response.is_pointer_button_down_on()
            && primary_down
            && response
                .interact_pointer_pos()
                .is_some_and(|p| canvas_rect.contains(p));

        // Krita-style Ctrl+Click (or Alt+Click) quick color picker on canvas
        if picker_held
            && (pressed_inside || response.clicked())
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
            return;
        }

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
                        && let Some((sp, _)) = samples.last().copied()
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
                        self.xform_dirty = true;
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
                    && let Some((sp, _)) = samples.last().copied()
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
                    self.set_selection(sel);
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
                    for (sp, _) in samples {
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
                    self.lasso_points.clear();
                    self.set_selection(sel);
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
                        let initial_force = samples.iter().find_map(|(_, f)| *f);
                        self.last_stylus_force = initial_force;
                        self.is_drawing = true;
                        self.stroke_p0 = None;
                        self.stroke_p1 = None;
                        self.stabilizer_pos = None;
                        self.smoothed_pressure = initial_force.unwrap_or(0.85).clamp(0.02, 1.0);
                        self.last_sample_time = now;
                        self.last_sample_screen = None;
                    }
                }

                if self.is_drawing {
                    let dt = (now - self.last_sample_time).max(0.004) as f32;
                    let p_smooth = self.brush.pressure_smoothing.clamp(0.0, 0.85);
                    let mut moving_count = 0usize;
                    let mut prev_pos = self.last_sample_screen;
                    for &(sp, _) in &samples {
                        if let Some(p0) = prev_pos
                            && p0.distance(sp) >= 0.35
                        {
                            moving_count += 1;
                        }
                        prev_pos = Some(sp);
                    }
                    let move_dt = if moving_count > 0 {
                        (dt / moving_count as f32).max(0.002)
                    } else {
                        dt
                    };

                    for (screen_pos, stylus_force) in samples {
                        if let Some(f) = stylus_force {
                            self.last_stylus_force = Some(f);
                        }
                        let effective_force = stylus_force.or(self.last_stylus_force);
                        let moved = self
                            .last_sample_screen
                            .is_none_or(|p0| p0.distance(screen_pos) >= 0.35);
                        let vel_target = if !moved && moving_count > 0 {
                            // Duplicate coalesced pointer event inside the same frame: hold pressure
                            self.smoothed_pressure
                        } else {
                            velocity_pressure(self.last_sample_screen, screen_pos, move_dt)
                        };
                        // Compute target pressure based on selected PressureMode
                        let target_pressure = match self.brush.pressure_mode {
                            PressureMode::Off => 1.0,
                            PressureMode::Pen => effective_force.unwrap_or(1.0),
                            PressureMode::Velocity => vel_target,
                            PressureMode::Auto => effective_force.unwrap_or(vel_target),
                        };
                        self.smoothed_pressure = self.smoothed_pressure * p_smooth
                            + target_pressure.clamp(0.02, 1.0) * (1.0 - p_smooth);
                        self.last_sample_screen = Some(screen_pos);
                        self.last_sample_time = now;

                        let raw_cp = to_canvas(screen_pos);
                        // Stabilizer weighted smoothing
                        let alpha = (1.0 - self.brush.smoothing).clamp(0.08, 1.0);
                        let p2 = match self.stabilizer_pos {
                            Some(prev_s) => prev_s.lerp(raw_cp, alpha),
                            None => raw_cp,
                        };
                        self.stabilizer_pos = Some(p2);

                        let dab_brush = self.brush.with_pressure(self.smoothed_pressure);

                        match (self.stroke_p0, self.stroke_p1) {
                            (None, _) => {
                                let dirty = self.project.draw_stroke_segment(
                                    p2.x,
                                    p2.y,
                                    p2.x,
                                    p2.y,
                                    &dab_brush,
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
                                    &dab_brush,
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
                                        &dab_brush,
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
                    && let Some((pos, _)) = samples.last().copied()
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
                            self.push_history(delta);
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
                        self.push_history(delta);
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
            ActiveTool::Text => {
                if response.clicked()
                    && let Some(pos) = response.interact_pointer_pos()
                    && canvas_rect.contains(pos)
                {
                    self.text_anchor = Some(to_canvas(pos));
                    self.text_draft.clear();
                }
            }
        }
    }
}

fn velocity_pressure(prev: Option<Pos2>, cur: Pos2, dt: f32) -> f32 {
    let Some(p0) = prev else {
        return 0.85;
    };
    let speed = p0.distance(cur) / dt.max(0.002);
    // Slow strokes -> near 1.0, fast strokes taper smoothly down toward 0.20
    (1.0 - (speed / 1800.0).clamp(0.0, 0.80)).clamp(0.20, 1.0)
}

fn paint_marching_ants(
    painter: &egui::Painter,
    segments: &[BoundarySegment],
    to_screen: &dyn Fn(Pos2) -> Pos2,
    phase: f32,
) {
    const DASH_LEN: f32 = 5.0;
    const PERIOD: f32 = 10.0;
    for &((x0, y0), (x1, y1)) in segments {
        let a = to_screen(Pos2::new(x0 as f32, y0 as f32));
        let b = to_screen(Pos2::new(x1 as f32, y1 as f32));
        painter.line_segment([a, b], Stroke::new(1.1, Color32::BLACK));

        let total = a.distance(b);
        if total < 0.5 {
            continue;
        }
        let dir = (b - a) / total;
        let offset = phase % PERIOD;
        let mut d = -offset;
        while d < total {
            let s0 = d.max(0.0);
            let s1 = (d + DASH_LEN).min(total);
            if s1 > s0 {
                painter.line_segment(
                    [a + dir * s0, a + dir * s1],
                    Stroke::new(1.1, Color32::WHITE),
                );
            }
            d += PERIOD;
        }
    }
}

impl eframe::App for LelesketchApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if self.last_usage_save.elapsed() >= Duration::from_secs(30) {
            self.save_config();
            self.last_usage_save = Instant::now();
        }
        if ctx.input(|i| i.viewport().close_requested()) {
            if self.has_unsaved_changes && !self.allow_close {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.pending_discard_action = Some(PendingDiscardAction::CloseWindow);
            } else {
                self.save_config();
            }
        }

        self.handle_dropped_files(&ctx);
        if self.audio_previewing && !self.audio_player.is_active() {
            self.audio_previewing = false;
        }
        let gift_blocking = self.gift_modal.open;
        if !gift_blocking && self.pending_discard_action.is_none() {
            self.handle_shortcuts(&ctx);
        }
        self.advance_playback(&ctx);
        self.sync_texture(&ctx);

        self.render_top_bar(ui);
        self.render_status_bar(ui);
        self.render_timeline_panel(ui);
        self.render_tool_dock(ui);
        self.render_right_dock(ui);
        self.render_canvas_viewport(ui);
        self.render_settings_window(&ctx);
        self.render_new_project_modal(&ctx);
        self.render_export_modal(&ctx);
        self.render_unsaved_changes_modal(&ctx);
        if self.gift_modal.render(&ctx) && !self.welcome_gift_seen {
            self.welcome_gift_seen = true;
            self.save_config();
        }
        self.sync_window_title(&ctx);

        if self.pending_dirty.is_some() || self.xform_dirty {
            self.sync_texture(&ctx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn velocity_pressure_tapers_fast_strokes_and_widens_slow_strokes() {
        let p_initial = velocity_pressure(None, Pos2::new(100.0, 100.0), 0.016);
        let p_slow = velocity_pressure(
            Some(Pos2::new(100.0, 100.0)),
            Pos2::new(101.0, 100.0),
            0.016,
        );
        let p_fast = velocity_pressure(
            Some(Pos2::new(100.0, 100.0)),
            Pos2::new(136.0, 100.0),
            0.016,
        );
        assert!((p_initial - 0.85).abs() < 0.01);
        assert!(p_slow > 0.90);
        assert!(p_fast <= 0.25);
        assert!(p_fast < p_slow);
    }

    #[test]
    fn app_icon_fits_within_x11_request_limit() {
        let icon = load_app_icon().expect("embedded app icon decodes");
        assert!(icon.width <= 128);
        assert!(icon.height <= 128);
        assert!(icon.rgba.len() <= 128 * 128 * 4);
    }
}
