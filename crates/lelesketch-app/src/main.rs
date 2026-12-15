//! Desktop UI shell for `lelesketch` powered by `eframe` (`egui` + `wgpu`).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod audio_player;
mod autosave;
mod clipboard;
mod color_wheel;
mod file_ui;
mod fonts;
mod gift;
mod icons;
mod panels;
mod popup;
mod presence;
mod reference;
mod settings;
mod shortcuts;
mod stylus;
mod tabs;
mod theme;
mod updater;

use std::sync::Arc;
use std::time::{Duration, Instant};

use color_wheel::ColorWheelState;
use eframe::egui::{self, Color32, Pos2, Rect, Sense, Stroke, Vec2};
use icons::{IconKind, icon_button};
use lelesketch_core::{
    BezierNode, BrushMode, BrushPreset, BrushSettings, BrushTip, CanvasBuffer, DirtyRect, FilterOp,
    FloatingTransform, GradientKind, HistoryEntry, HistoryStack, Language, LayerMetaSnapshot,
    LayerTrack, OutlineCache, OutlinePosition, PixelDelta, PressureMode, Project, Rgba,
    SelectionMask, ShapeKind, ShapeOptions, StrokeRecorder, TextKey, TextLayerData,
    apply_filter_to_buffer, decode_icon_rgba, measure_text_box, sample_bezier_path,
};
use settings::SettingsTab;
use shortcuts::{AppAction, LayoutConfig, PenConfig, ShortcutMap, UserConfig};
use theme::{ThemeConfig, apply_studio_theme, scrub_bar};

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
            let app = LelesketchApp::new();
            apply_studio_theme(&cc.egui_ctx, &app.theme_cfg);
            Ok(Box::new(app))
        }),
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ActiveTool {
    MoveTransform,
    RectSelect,
    LassoSelect,
    MagicWand,
    Brush,
    Smudge,
    Eraser,
    Bucket,
    Gradient,
    Shape,
    Ruler,
    Eyedropper,
    Text,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TransformDragMode {
    Move,
    ScaleCorner(usize),
    ScaleEdge(usize),
    PerspectiveCorner(usize),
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
    OpenProjectPath(std::path::PathBuf),
    CloseTab(usize),
    CloseWindow,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BezierDragMode {
    NewHandle(usize),
    MoveAnchor(usize),
    DragInHandle(usize),
    DragOutHandle(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FilterKind {
    Hsl,
    BrightnessContrast,
    GaussianBlur,
    AutoOutline,
}

pub(crate) struct ActiveFilterModal {
    pub kind: FilterKind,
    pub layer_id: u64,
    pub frame_idx: usize,
    pub original_cel: CanvasBuffer,
    pub alpha_lock: bool,
    pub hue_deg: f32,
    pub saturation: f32,
    pub lightness: f32,
    pub brightness: f32,
    pub contrast: f32,
    pub blur_radius: f32,
    pub outline_width: u32,
    pub outline_color: Rgba,
    pub outline_pixelated: bool,
    pub outline_position: OutlinePosition,
    pub outline_cache: Option<OutlineCache>,
    pub preview_dirty: bool,
}

impl ActiveFilterModal {
    fn to_op(&self) -> FilterOp {
        match self.kind {
            FilterKind::Hsl => FilterOp::AdjustHsl {
                hue_deg: self.hue_deg,
                saturation: self.saturation,
                lightness: self.lightness,
            },
            FilterKind::BrightnessContrast => FilterOp::BrightnessContrast {
                brightness: self.brightness,
                contrast: self.contrast,
            },
            FilterKind::GaussianBlur => FilterOp::GaussianBlur {
                radius: self.blur_radius,
            },
            FilterKind::AutoOutline => FilterOp::AutoOutline {
                width: self.outline_width,
                color: self.outline_color,
                pixelated: self.outline_pixelated,
                position: self.outline_position,
            },
        }
    }

    fn render_preview(&self, selection: Option<&SelectionMask>) -> (CanvasBuffer, DirtyRect) {
        if let Some(cache) = &self.outline_cache
            && self.kind == FilterKind::AutoOutline
        {
            let buf = cache.render(
                &self.original_cel,
                self.outline_width,
                self.outline_color,
                self.outline_pixelated,
                self.outline_position,
                self.alpha_lock,
                selection,
            );
            return (buf, cache.bounds);
        }
        let op = self.to_op();
        let (buf, _) = apply_filter_to_buffer(&self.original_cel, op, self.alpha_lock, selection);
        let full = buf.full_rect();
        (buf, full)
    }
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

#[derive(Debug, Clone, Copy)]
pub(crate) struct ViewportTransform {
    pub(crate) screen_center: Pos2,
    pub(crate) canvas_w: f32,
    pub(crate) canvas_h: f32,
    pub(crate) scale: f32,
    sin_a: f32,
    cos_a: f32,
    sx: f32,
}

impl ViewportTransform {
    #[must_use]
    pub(crate) fn new(
        screen_center: Pos2,
        canvas_w: f32,
        canvas_h: f32,
        scale: f32,
        rotation_rad: f32,
        mirror_x: bool,
    ) -> Self {
        let (sin_a, cos_a) = rotation_rad.sin_cos();
        let sx = if mirror_x { -1.0 } else { 1.0 };
        Self {
            screen_center,
            canvas_w,
            canvas_h,
            scale,
            sin_a,
            cos_a,
            sx,
        }
    }

    #[must_use]
    pub(crate) fn to_screen(self, cp: Pos2) -> Pos2 {
        let dx = (cp.x - self.canvas_w * 0.5) * self.scale * self.sx;
        let dy = (cp.y - self.canvas_h * 0.5) * self.scale;
        Pos2::new(
            self.screen_center.x + dx * self.cos_a - dy * self.sin_a,
            self.screen_center.y + dx * self.sin_a + dy * self.cos_a,
        )
    }

    #[must_use]
    pub(crate) fn to_canvas(self, sp: Pos2) -> Pos2 {
        let vx = sp.x - self.screen_center.x;
        let vy = sp.y - self.screen_center.y;
        let rx = vx * self.cos_a + vy * self.sin_a;
        let ry = -vx * self.sin_a + vy * self.cos_a;
        Pos2::new(
            rx / (self.scale * self.sx) + self.canvas_w * 0.5,
            ry / self.scale + self.canvas_h * 0.5,
        )
    }

    #[must_use]
    pub(crate) fn contains_screen(self, sp: Pos2) -> bool {
        let cp = self.to_canvas(sp);
        cp.x >= 0.0 && cp.y >= 0.0 && cp.x <= self.canvas_w && cp.y <= self.canvas_h
    }

    #[must_use]
    pub(crate) fn corners_screen(self) -> [Pos2; 4] {
        [
            self.to_screen(Pos2::ZERO),
            self.to_screen(Pos2::new(self.canvas_w, 0.0)),
            self.to_screen(Pos2::new(self.canvas_w, self.canvas_h)),
            self.to_screen(Pos2::new(0.0, self.canvas_h)),
        ]
    }
}

pub(crate) struct LelesketchApp {
    pub(crate) project: Project,
    pub(crate) tool: ActiveTool,
    pub(crate) active_preset: Option<BrushPreset>,
    pub(crate) brush: BrushSettings,
    pub(crate) fg_color: Rgba,
    pub(crate) bg_color: Rgba,
    pub(crate) palette: Vec<Rgba>,
    pub(crate) bucket_tolerance: u8,
    bucket_expand: u8,
    bucket_all_layers: bool,
    smudge_blur_mode: bool,
    shape_kind: ShapeKind,
    shape_opts: ShapeOptions,
    shape_points: Vec<Pos2>,
    bezier_nodes: Vec<BezierNode>,
    bezier_closed: bool,
    bezier_drag: Option<BezierDragMode>,
    shape_drag: Option<(Pos2, Pos2)>,
    gradient_kind: GradientKind,
    gradient_transparent: bool,
    gradient_drag: Option<(Pos2, Pos2)>,
    pixel_grid_enabled: bool,
    perspective_points_count: u8,
    perspective_vps: [Pos2; 3],
    perspective_snap: bool,
    dragging_vp: Option<usize>,
    dragging_symmetry: bool,
    active_filter: Option<ActiveFilterModal>,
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
    os_clipboard: clipboard::OsClipboardBridge,
    pub(crate) floating_transform: Option<FloatingTransform>,
    floating_tex: Option<egui::TextureHandle>,
    above_overlay_tex: Option<egui::TextureHandle>,
    floating_tex_dirty: bool,
    transform_perspective: bool,
    transform_snapshot: Option<(u64, usize, CanvasBuffer)>,
    transform_drag: Option<(TransformDragMode, Pos2)>,
    pub(crate) xform_dirty: bool,
    wand_tolerance: u8,
    wand_contiguous: bool,
    wand_all_layers: bool,
    ruler_anchor: Option<Pos2>,
    ruler_current: Option<Pos2>,
    pub(crate) quick_popup_pos: Option<Pos2>,
    pub(crate) text_anchor: Option<Pos2>,
    pub(crate) text_draft: String,
    pub(crate) text_font_size: f32,
    pub(crate) text_font_name: String,
    pub(crate) font_search: String,
    pub(crate) editing_text_layer_id: Option<u64>,
    editing_text_snapshot: Option<(u64, LayerMetaSnapshot, Option<CanvasBuffer>)>,
    text_drag_offset: Option<Vec2>,
    pub(crate) fonts: fonts::FontCatalog,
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
    pub(crate) stylus_monitor: stylus::StylusMonitor,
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
    pub(crate) tabs: Vec<tabs::DocumentTab>,
    pub(crate) active_tab_idx: usize,
    pub(crate) view_rotation_rad: f32,
    pub(crate) view_mirror_x: bool,
    scrub_rotate_anchor: Option<Pos2>,
    pub(crate) ref_image: reference::ReferenceImageState,
    pub(crate) autosave: autosave::AutosaveManager,
    pub(crate) theme_cfg: ThemeConfig,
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
            bucket_expand: 1,
            bucket_all_layers: false,
            smudge_blur_mode: false,
            shape_kind: ShapeKind::Rect,
            shape_opts: ShapeOptions::default(),
            shape_points: Vec::new(),
            bezier_nodes: Vec::new(),
            bezier_closed: false,
            bezier_drag: None,
            shape_drag: None,
            gradient_kind: GradientKind::Linear,
            gradient_transparent: false,
            gradient_drag: None,
            pixel_grid_enabled: false,
            perspective_points_count: 0,
            perspective_vps: [
                Pos2::new(180.0, 270.0),
                Pos2::new(780.0, 270.0),
                Pos2::new(480.0, -160.0),
            ],
            perspective_snap: false,
            dragging_vp: None,
            dragging_symmetry: false,
            active_filter: None,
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
            os_clipboard: clipboard::OsClipboardBridge::default(),
            floating_transform: None,
            floating_tex: None,
            above_overlay_tex: None,
            floating_tex_dirty: false,
            transform_perspective: false,
            transform_snapshot: None,
            transform_drag: None,
            xform_dirty: false,
            wand_tolerance: 24,
            wand_contiguous: true,
            wand_all_layers: false,
            ruler_anchor: None,
            ruler_current: None,
            quick_popup_pos: None,
            text_anchor: None,
            text_draft: String::new(),
            text_font_size: 32.0,
            text_font_name: String::new(),
            font_search: String::new(),
            editing_text_layer_id: None,
            editing_text_snapshot: None,
            text_drag_offset: None,
            fonts: fonts::FontCatalog::new(font_bytes),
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
            stylus_monitor: stylus::StylusMonitor::start(),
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
            tabs: vec![tabs::DocumentTab::placeholder()],
            active_tab_idx: 0,
            view_rotation_rad: 0.0,
            view_mirror_x: false,
            scrub_rotate_anchor: None,
            ref_image: reference::ReferenceImageState::default(),
            autosave: autosave::AutosaveManager::new(shortcuts::app_data_dir()),
            theme_cfg: cfg.theme,
        }
    }

    pub(crate) fn is_current_tab_clean_untitled(&self) -> bool {
        !self.has_unsaved_changes
            && self.current_project_path.is_none()
            && self.history.undo_entries().is_empty()
    }

    pub(crate) fn first_dirty_tab(&self) -> Option<usize> {
        self.tabs.iter().enumerate().find_map(|(i, tab)| {
            let dirty = if i == self.active_tab_idx {
                self.has_unsaved_changes
            } else {
                tab.has_unsaved_changes
            };
            dirty.then_some(i)
        })
    }

    pub(crate) fn any_tab_unsaved(&self) -> bool {
        self.first_dirty_tab().is_some()
    }

    fn clear_active_tool_transients(&mut self) {
        self.bezier_nodes.clear();
        self.bezier_drag = None;
        self.shape_points.clear();
        self.shape_drag = None;
        self.gradient_drag = None;
        self.rect_select_anchor = None;
        self.rect_select_current = None;
        self.lasso_points.clear();
        self.ruler_anchor = None;
        self.ruler_current = None;
        self.dragging_vp = None;
        self.dragging_symmetry = false;
        self.active_filter = None;
        self.text_anchor = None;
        self.editing_text_layer_id = None;
        self.editing_text_snapshot = None;
    }

    fn snapshot_active_tab(&mut self) -> tabs::DocumentTab {
        tabs::DocumentTab {
            project: std::mem::replace(&mut self.project, Project::new(1, 1)),
            history: std::mem::replace(&mut self.history, HistoryStack::new(64)),
            current_project_path: self.current_project_path.take(),
            has_unsaved_changes: self.has_unsaved_changes,
            zoom: self.zoom,
            pan: self.pan,
            view_rotation_rad: self.view_rotation_rad,
            view_mirror_x: self.view_mirror_x,
            selection: self.selection.take(),
            selection_segments: std::mem::take(&mut self.selection_segments),
            floating_transform: self.floating_transform.take(),
            transform_snapshot: self.transform_snapshot.take(),
            sound_panel_open: self.sound_panel_open,
        }
    }

    fn restore_tab(&mut self, tab: tabs::DocumentTab) {
        self.project = tab.project;
        self.history = tab.history;
        self.current_project_path = tab.current_project_path;
        self.has_unsaved_changes = tab.has_unsaved_changes;
        self.zoom = tab.zoom;
        self.pan = tab.pan;
        self.view_rotation_rad = tab.view_rotation_rad;
        self.view_mirror_x = tab.view_mirror_x;
        self.selection = tab.selection;
        self.selection_segments = tab.selection_segments;
        self.floating_transform = tab.floating_transform;
        self.transform_snapshot = tab.transform_snapshot;
        self.sound_panel_open = tab.sound_panel_open;
        self.floating_tex = None;
        self.floating_tex_dirty = false;
        self.above_overlay_tex = None;
        self.xform_dirty = self.floating_transform.is_some();
        self.last_tex_nearest = false;
    }

    pub(crate) fn replace_active_tab_with_project(
        &mut self,
        project: Project,
        path: Option<std::path::PathBuf>,
        unsaved: bool,
    ) {
        self.commit_active_text_edit();
        self.commit_floating_transform();
        self.clear_active_tool_transients();
        self.clear_selection();
        self.history.clear();
        self.stop_audio_playback();
        self.is_playing = false;
        self.sound_panel_open = project.audio.is_some();
        self.project = project;
        self.current_project_path = path;
        self.has_unsaved_changes = unsaved;
        self.zoom = 1.0;
        self.pan = Vec2::ZERO;
        self.view_rotation_rad = 0.0;
        self.view_mirror_x = false;
        self.last_tex_nearest = false;
        self.invalidate_full_canvas();
    }

    pub(crate) fn open_new_tab_with_project(
        &mut self,
        project: Project,
        path: Option<std::path::PathBuf>,
        unsaved: bool,
    ) {
        self.commit_active_text_edit();
        self.commit_floating_transform();
        self.clear_active_tool_transients();
        self.stop_audio_playback();
        self.is_playing = false;
        self.tabs[self.active_tab_idx] = self.snapshot_active_tab();
        self.tabs.push(tabs::DocumentTab::placeholder());
        self.active_tab_idx = self.tabs.len() - 1;
        self.replace_active_tab_with_project(project, path, unsaved);
    }

    pub(crate) fn create_blank_new_tab(&mut self) {
        let mut project = Project::new(self.project.width, self.project.height);
        project.fps = self.project.fps;
        project.background = self.project.background;
        if let Some(first) = project.layers.first_mut() {
            first.name = format!("{} 1", self.language.text(TextKey::LayerDefaultName));
        }
        self.open_new_tab_with_project(project, None, false);
    }

    pub(crate) fn switch_to_tab(&mut self, idx: usize) {
        if idx == self.active_tab_idx || idx >= self.tabs.len() {
            return;
        }
        self.commit_active_text_edit();
        self.commit_floating_transform();
        self.clear_active_tool_transients();
        self.stop_audio_playback();
        self.is_playing = false;
        self.tabs[self.active_tab_idx] = self.snapshot_active_tab();
        let next = std::mem::replace(&mut self.tabs[idx], tabs::DocumentTab::placeholder());
        self.active_tab_idx = idx;
        self.restore_tab(next);
        self.invalidate_full_canvas();
    }

    pub(crate) fn close_tab(&mut self, idx: usize) {
        if self.tabs.len() <= 1 || idx >= self.tabs.len() {
            return;
        }
        let dirty = if idx == self.active_tab_idx {
            self.has_unsaved_changes
        } else {
            self.tabs[idx].has_unsaved_changes
        };
        if dirty {
            self.switch_to_tab(idx);
            self.pending_discard_action = Some(PendingDiscardAction::CloseTab(idx));
        } else {
            self.force_close_tab(idx);
        }
    }

    pub(crate) fn force_close_tab(&mut self, idx: usize) {
        if self.tabs.len() <= 1 || idx >= self.tabs.len() {
            return;
        }
        if idx == self.active_tab_idx {
            let next_idx = if idx > 0 { idx - 1 } else { 1 };
            self.switch_to_tab(next_idx);
        }
        self.tabs.remove(idx);
        if self.active_tab_idx > idx {
            self.active_tab_idx -= 1;
        }
        self.invalidate_full_canvas();
    }

    pub(crate) fn jump_to_history_step(&mut self, target_undo_len: usize) {
        self.cancel_floating_transform();
        let cur = self.history.undo_entries().len();
        if target_undo_len < cur {
            for _ in 0..(cur - target_undo_len) {
                self.perform_undo();
            }
        } else if target_undo_len > cur {
            for _ in 0..(target_undo_len - cur) {
                self.perform_redo();
            }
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
            PendingDiscardAction::OpenProjectPath(path) => {
                self.load_project_from_path(&path);
            }
            PendingDiscardAction::CloseTab(idx) => {
                self.force_close_tab(idx);
            }
            PendingDiscardAction::CloseWindow => {
                self.autosave.clear_recovery();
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
            theme: self.theme_cfg,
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
            self.floating_tex_dirty = true;
        }
    }

    pub(crate) fn t(&self, key: TextKey) -> &'static str {
        self.language.text(key)
    }

    pub(crate) fn invalidate_full_canvas(&mut self) {
        self.full_rebuild_needed = true;
        self.pending_dirty = None;
        self.xform_dirty = false;
        self.above_overlay_tex = None;
        if self.floating_transform.is_none() {
            self.floating_tex = None;
            self.floating_tex_dirty = false;
        }
    }

    pub(crate) fn set_fg_color(&mut self, color: Rgba) {
        self.fg_color = color;
        self.brush.color = color;
        self.color_wheel.set_from_rgba(color);
        if let Some(lid) = self.editing_text_layer_id
            && let Some(layer) = self.project.layers.iter_mut().find(|l| l.id == lid)
            && let Some(td) = layer.text_data.as_mut()
            && td.color != color
        {
            td.color = color;
            self.refresh_editing_text_cel();
        }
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
            self.commit_active_text_edit();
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
        self.clear_active_shape();
        self.gradient_drag = None;
        self.dragging_vp = None;
        self.dragging_symmetry = false;
        self.text_drag_offset = None;

        match tool {
            ActiveTool::Eraser => self.brush.mode = BrushMode::Eraser,
            ActiveTool::Smudge => {
                self.brush.mode = if self.smudge_blur_mode {
                    BrushMode::Blur
                } else {
                    BrushMode::Smudge
                };
            }
            ActiveTool::Brush | ActiveTool::Ruler => {
                self.brush.mode = BrushMode::Brush;
                self.brush.color = self.fg_color;
            }
            _ => {}
        }
    }

    pub(crate) fn begin_editing_text_layer(&mut self, layer_id: u64) {
        if self.editing_text_layer_id == Some(layer_id) {
            return;
        }
        self.commit_active_text_edit();
        let frame_idx = self.project.active_frame;
        if let Some(layer) = self.project.layers.iter().find(|l| l.id == layer_id)
            && let Some(td) = &layer.text_data
        {
            self.text_font_size = td.font_size;
            self.text_font_name = td.font_name.clone();
            self.editing_text_snapshot = Some((
                layer_id,
                layer.meta_snapshot(),
                layer.cels.get(&frame_idx).cloned(),
            ));
            self.editing_text_layer_id = Some(layer_id);
            self.select_tool(ActiveTool::Text);
        }
    }

    pub(crate) fn refresh_editing_text_cel(&mut self) {
        let Some(lid) = self.editing_text_layer_id else {
            return;
        };
        let w = self.project.width;
        let h = self.project.height;
        let frame_idx = self.project.active_frame;
        if let Some(layer) = self.project.layers.iter_mut().find(|l| l.id == lid)
            && let Some(td) = layer.text_data.clone()
        {
            let mut cel = CanvasBuffer::new(w, h);
            let font_bytes = self.fonts.bytes_for(&td.font_name);
            let stamp = lelesketch_core::TextStamp {
                font_bytes,
                text: &td.text,
                origin_x: td.origin_x,
                origin_y: td.origin_y,
                font_size: td.font_size,
                color: td.color,
            };
            lelesketch_core::rasterize_text(&mut cel, &stamp, false, None);
            layer.cels.insert(frame_idx, cel);
            self.mark_unsaved();
            self.invalidate_full_canvas();
        }
    }

    pub(crate) fn apply_text_style_to_active_layer(&mut self) {
        if let Some(lid) = self.editing_text_layer_id {
            if let Some(layer) = self.project.layers.iter_mut().find(|l| l.id == lid)
                && let Some(td) = layer.text_data.as_mut()
            {
                td.font_size = self.text_font_size;
                td.font_name = self.text_font_name.clone();
                self.refresh_editing_text_cel();
            }
            return;
        }
        let active_idx = self.project.active_layer;
        if let Some(mut td) = self
            .project
            .layers
            .get(active_idx)
            .and_then(|l| l.text_data.clone())
        {
            td.font_size = self.text_font_size;
            td.font_name = self.text_font_name.clone();
            let font_bytes = self.fonts.bytes_for(&td.font_name).to_vec();
            if let Some(entry) = self.project.update_text_layer(active_idx, td, &font_bytes) {
                self.push_history(entry);
                self.invalidate_full_canvas();
            }
        }
    }

    pub(crate) fn commit_active_text_edit(&mut self) {
        let Some(lid) = self.editing_text_layer_id.take() else {
            self.editing_text_snapshot = None;
            return;
        };
        let snap = self.editing_text_snapshot.take();
        self.text_drag_offset = None;
        let frame_idx = self.project.active_frame;
        if let Some((snap_id, before_meta, before_cel)) = snap
            && snap_id == lid
            && let Some((idx, layer)) = self
                .project
                .layers
                .iter()
                .enumerate()
                .find(|(_, l)| l.id == lid)
        {
            let after_meta = layer.meta_snapshot();
            let after_cel = layer.cels.get(&frame_idx).cloned();
            if before_meta != after_meta || before_cel != after_cel {
                self.push_history(HistoryEntry::Batch(vec![
                    HistoryEntry::LayerProps {
                        layer_id: lid,
                        before: before_meta,
                        after: after_meta,
                    },
                    HistoryEntry::ReplaceCel {
                        layer_id: lid,
                        frame_idx,
                        before_cel,
                        after_cel,
                        prev_active_layer: idx,
                        prev_active_frame: frame_idx,
                    },
                ]));
            }
        }
    }

    fn open_filter_modal(&mut self, kind: FilterKind) {
        self.commit_floating_transform();
        self.commit_active_text_edit();
        if !self.project.can_paint_layer(self.project.active_layer) {
            return;
        }
        let w = self.project.width;
        let h = self.project.height;
        let frame_idx = self.project.active_frame;
        let original_cel = self
            .project
            .active_cel_ref()
            .cloned()
            .unwrap_or_else(|| CanvasBuffer::new(w, h));
        let Some(layer) = self.project.active_layer_ref() else {
            return;
        };
        let outline_cache =
            (kind == FilterKind::AutoOutline).then(|| OutlineCache::build(&original_cel, 26));
        self.active_filter = Some(ActiveFilterModal {
            kind,
            layer_id: layer.id,
            frame_idx,
            original_cel,
            alpha_lock: layer.alpha_lock,
            hue_deg: 0.0,
            saturation: 0.0,
            lightness: 0.0,
            brightness: 0.0,
            contrast: 0.0,
            blur_radius: 4.0,
            outline_width: 3,
            outline_color: self.fg_color,
            outline_pixelated: false,
            outline_position: OutlinePosition::Outside,
            outline_cache,
            preview_dirty: true,
        });
    }

    fn apply_active_filter_modal(&mut self) {
        let Some(modal) = self.active_filter.take() else {
            return;
        };
        if self.project.active_frame != modal.frame_idx
            || self
                .project
                .active_layer_ref()
                .is_none_or(|l| l.id != modal.layer_id)
        {
            self.invalidate_full_canvas();
            return;
        }
        let op = modal.to_op();
        if let Some(delta) = self
            .project
            .apply_filter_active_cel(op, self.selection.as_ref())
        {
            self.push_history(delta);
        }
        self.invalidate_full_canvas();
    }

    fn clear_active_shape(&mut self) {
        self.shape_points.clear();
        self.bezier_nodes.clear();
        self.bezier_closed = false;
        self.bezier_drag = None;
        self.shape_drag = None;
    }

    fn has_pending_shape(&self) -> bool {
        !self.shape_points.is_empty() || !self.bezier_nodes.is_empty()
    }

    fn commit_active_shape(&mut self) {
        let mut opts = self.shape_opts;
        opts.stroke_width = self.brush.size.clamp(1.0, 96.0);
        let delta = match self.shape_kind {
            ShapeKind::Polygon => {
                if self.shape_points.len() < 2 {
                    self.clear_active_shape();
                    return;
                }
                let pts: Vec<(f32, f32)> = self.shape_points.iter().map(|p| (p.x, p.y)).collect();
                self.project.draw_shape_active_cel(
                    ShapeKind::Polygon,
                    &pts,
                    self.fg_color,
                    opts,
                    self.selection.as_ref(),
                )
            }
            ShapeKind::Bezier => {
                if self.bezier_nodes.len() < 2 {
                    self.clear_active_shape();
                    return;
                }
                let mut stroke_brush = self.brush;
                stroke_brush.mode = BrushMode::Brush;
                stroke_brush.color = self.fg_color;
                self.project.draw_bezier_path_active_cel(
                    &self.bezier_nodes,
                    self.bezier_closed,
                    opts,
                    &stroke_brush,
                    self.selection.as_ref(),
                )
            }
            _ => None,
        };
        if let Some(d) = delta {
            self.record_dirty(Some(d.rect));
            self.push_history(d);
        }
        self.clear_active_shape();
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
                self.floating_tex = None;
                self.floating_tex_dirty = true;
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
        self.floating_tex = None;
        self.above_overlay_tex = None;
        self.floating_tex_dirty = false;
        self.transform_perspective = false;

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
        self.floating_tex = None;
        self.above_overlay_tex = None;
        self.floating_tex_dirty = false;
        self.transform_perspective = false;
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
        self.floating_tex = None;
        self.above_overlay_tex = None;
        self.floating_tex_dirty = false;
        self.transform_perspective = false;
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
            self.os_clipboard.write_image(&xform.content);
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
                self.os_clipboard.write_image(&copied);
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
                self.os_clipboard.write_image(&copied);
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
        self.paste_clipboard_for_region(None);
    }

    fn paste_clipboard_for_region(&mut self, region: Option<WorkRegion>) {
        match region {
            Some(WorkRegion::Layers) if matches!(self.clipboard, Some(AppClipboard::Layer(_))) => {
                if let Some(AppClipboard::Layer(layer)) = self.clipboard.clone() {
                    self.commit_floating_transform();
                    let entry = self.project.paste_layer(layer);
                    self.push_history(entry);
                    self.invalidate_full_canvas();
                }
                return;
            }
            Some(WorkRegion::Timeline)
                if matches!(self.clipboard, Some(AppClipboard::Frame { .. })) =>
            {
                if let Some(AppClipboard::Frame { hold, cels }) = self.clipboard.clone() {
                    self.commit_floating_transform();
                    let entry = self.project.paste_frame_snapshot(hold, &cels);
                    self.push_history(entry);
                    self.invalidate_full_canvas();
                }
                return;
            }
            _ => {}
        }

        if let Some((ext_buf, matches_internal)) = self.os_clipboard.read_image() {
            if matches_internal
                && let Some(AppClipboard::Pixels { buf, x, y }) = self.clipboard.clone()
            {
                self.place_pasted_pixels(buf, x + 12.0, y + 12.0, 1.0);
            } else {
                let bw = ext_buf.width().max(1) as f32;
                let bh = ext_buf.height().max(1) as f32;
                let cw = self.project.width.max(1) as f32;
                let ch = self.project.height.max(1) as f32;
                let ox = (cw - bw) * 0.5;
                let oy = (ch - bh) * 0.5;
                let scale = if bw > cw || bh > ch {
                    (cw / bw).min(ch / bh).clamp(0.05, 1.0)
                } else {
                    1.0
                };
                self.place_pasted_pixels(ext_buf, ox, oy, scale);
            }
            return;
        }

        let Some(item) = self.clipboard.clone() else {
            return;
        };
        match item {
            AppClipboard::Pixels { buf, x, y } => {
                self.place_pasted_pixels(buf, x + 12.0, y + 12.0, 1.0);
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

    fn place_pasted_pixels(&mut self, buf: CanvasBuffer, x: f32, y: f32, scale: f32) {
        if let Some(layer) = self.project.active_layer_ref() {
            if layer.text_data.is_some() {
                self.status_notice = Some((self.t(TextKey::TextLayerReadOnly).to_owned(), true));
                return;
            }
            if layer.is_group
                || self
                    .project
                    .is_layer_effectively_locked(self.project.active_layer)
            {
                return;
            }
        }
        self.commit_floating_transform();
        self.clear_selection();
        let frame_idx = self.project.active_frame;
        let resolved = self
            .project
            .active_cel_ref()
            .cloned()
            .unwrap_or_else(|| CanvasBuffer::new(self.project.width, self.project.height));
        if let Some((layer_id, cel)) = self.project.ensure_active_cel_mut() {
            if !cel.has_ink() && resolved.has_ink() {
                *cel = resolved;
            }
            self.transform_snapshot = Some((layer_id, frame_idx, cel.clone()));
            let mut xform = FloatingTransform::new(buf, x, y);
            xform.scale_x = scale;
            xform.scale_y = scale;
            self.floating_transform = Some(xform);
            self.floating_tex = None;
            self.floating_tex_dirty = true;
            self.xform_dirty = true;
            self.tool = ActiveTool::MoveTransform;
            self.status_notice = None;
            self.mark_unsaved();
            self.invalidate_full_canvas();
        }
    }

    pub(crate) fn invert_selection(&mut self) {
        if let Some(sel) = &self.selection {
            self.set_selection(sel.inverted());
        } else {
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
    }

    pub(crate) fn grow_or_shrink_selection(&mut self, delta: i32) {
        if let Some(sel) = &self.selection {
            self.set_selection(sel.resized(delta));
        }
    }

    pub(crate) fn feather_selection(&mut self, radius: f32) {
        if let Some(sel) = &self.selection {
            self.set_selection(sel.feathered(radius));
        }
    }

    pub(crate) fn select_active_layer_alpha(&mut self) {
        if let Some(cel) = self.project.active_cel_ref() {
            self.set_selection(SelectionMask::from_alpha(cel, 0));
        } else {
            self.clear_selection();
        }
    }

    fn center_floating_transform(&mut self) {
        if let Some(xform) = &mut self.floating_transform {
            let (cx, cy) = xform.center();
            let target_x = self.project.width as f32 * 0.5;
            let target_y = self.project.height as f32 * 0.5;
            xform.translate_x += target_x - cx;
            xform.translate_y += target_y - cy;
            self.xform_dirty = true;
        }
    }

    fn fit_floating_transform_to_canvas(&mut self) {
        if let Some(xform) = &mut self.floating_transform {
            let bw = xform.content.width().max(1) as f32;
            let bh = xform.content.height().max(1) as f32;
            let cw = self.project.width.max(1) as f32;
            let ch = self.project.height.max(1) as f32;
            let fit = (cw / bw).min(ch / bh).clamp(0.05, 8.0);
            xform.rotation_rad = 0.0;
            xform.corner_offsets = [(0.0, 0.0); 4];
            xform.scale_x = fit;
            xform.scale_y = fit;
            let (cx, cy) = xform.center();
            xform.translate_x += cw * 0.5 - cx;
            xform.translate_y += ch * 0.5 - cy;
            self.xform_dirty = true;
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
        let widget_text_focused =
            ctx.text_edit_focused() || self.text_anchor.is_some() || self.renaming_layer.is_some();
        if widget_text_focused {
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

        // Direct on-canvas typing onto the active dedicated Text Layer
        if let Some(lid) = self.editing_text_layer_id {
            let (typed, backspace, enter, esc, finish_combo) = ctx.input(|i| {
                let cmd = i.modifiers.ctrl || i.modifiers.mac_cmd;
                let mut text_in = String::new();
                for ev in &i.events {
                    match ev {
                        egui::Event::Text(s) => text_in.push_str(s),
                        egui::Event::Paste(s) => text_in.push_str(s),
                        _ => {}
                    }
                }
                let bs = i.key_pressed(egui::Key::Backspace);
                let ent = i.key_pressed(egui::Key::Enter);
                let esc_k = i.key_pressed(egui::Key::Escape);
                (text_in, bs, ent, esc_k, cmd && ent)
            });
            let mut changed = false;
            if let Some(layer) = self.project.layers.iter_mut().find(|l| l.id == lid)
                && let Some(td) = layer.text_data.as_mut()
            {
                if !typed.is_empty() {
                    td.text.push_str(&typed);
                    changed = true;
                }
                if backspace && !td.text.is_empty() {
                    td.text.pop();
                    changed = true;
                }
                if enter && !finish_combo {
                    td.text.push('\n');
                    changed = true;
                }
            }
            if changed {
                self.refresh_editing_text_cel();
            }
            if esc || finish_combo {
                self.commit_active_text_edit();
            }
            return;
        }

        let space_is_play_pause = self.shortcuts.is_plain_space(AppAction::PlayPause);
        let (
            enter_pressed,
            esc_pressed,
            backspace_pressed,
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
                i.key_pressed(egui::Key::Backspace),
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

        if backspace_pressed && self.tool == ActiveTool::Shape && self.has_pending_shape() {
            if self.shape_kind == ShapeKind::Bezier {
                if self.bezier_closed {
                    self.bezier_closed = false;
                } else {
                    self.bezier_nodes.pop();
                }
            } else {
                self.shape_points.pop();
            }
            return;
        }
        if enter_pressed && self.active_filter.is_some() {
            self.apply_active_filter_modal();
            return;
        }
        if esc_pressed && self.active_filter.is_some() {
            self.active_filter = None;
            self.invalidate_full_canvas();
            return;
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
        if enter_pressed && self.tool == ActiveTool::Shape && self.has_pending_shape() {
            self.commit_active_shape();
            return;
        }
        if esc_pressed {
            if self.quick_popup_pos.is_some() {
                self.quick_popup_pos = None;
            } else if self.floating_transform.is_some() {
                self.cancel_floating_transform();
            } else if self.has_pending_shape() {
                self.clear_active_shape();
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
            Some(3) => self.open_project_dialog(),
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
            AppAction::ToolSmudge => self.select_tool(ActiveTool::Smudge),
            AppAction::ToolEraser => {
                if self.tool == ActiveTool::Eraser {
                    self.select_tool(ActiveTool::Brush);
                } else {
                    self.select_tool(ActiveTool::Eraser);
                }
            }
            AppAction::ToolBucket => self.select_tool(ActiveTool::Bucket),
            AppAction::ToolGradient => self.select_tool(ActiveTool::Gradient),
            AppAction::ToolShape => self.select_tool(ActiveTool::Shape),
            AppAction::ToolRuler => self.select_tool(ActiveTool::Ruler),
            AppAction::ToolMoveTransform => self.select_tool(ActiveTool::MoveTransform),
            AppAction::ToolRectSelect => self.select_tool(ActiveTool::RectSelect),
            AppAction::ToolLassoSelect => self.select_tool(ActiveTool::LassoSelect),
            AppAction::ToolMagicWand => self.select_tool(ActiveTool::MagicWand),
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
            AppAction::Paste => self.paste_clipboard_for_region(Some(self.target_region(ctx))),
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
            AppAction::InvertSelection => self.invert_selection(),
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

    fn ensure_floating_gpu_textures(
        &mut self,
        ctx: &egui::Context,
        tex_opts: egui::TextureOptions,
    ) {
        if let Some(xform) = &self.floating_transform
            && (self.floating_tex.is_none() || self.floating_tex_dirty)
        {
            let img = egui::ColorImage::from_rgba_unmultiplied(
                [
                    xform.content.width() as usize,
                    xform.content.height() as usize,
                ],
                xform.content.as_bytes(),
            );
            match &mut self.floating_tex {
                Some(tex) => tex.set(img, tex_opts),
                None => {
                    self.floating_tex =
                        Some(ctx.load_texture("canvas_floating_xform", img, tex_opts));
                }
            }
            self.floating_tex_dirty = false;
        }
    }

    fn sync_texture(&mut self, ctx: &egui::Context) {
        let tex_opts = if self.last_tex_nearest {
            egui::TextureOptions::NEAREST
        } else {
            egui::TextureOptions::LINEAR
        };

        if self.full_rebuild_needed || self.canvas_texture.is_none() {
            let show_onion = !self.is_playing && self.layout.animation_enabled;
            let underlay = self.project.render_underlay(show_onion);
            let mut composite = if self.floating_transform.is_some() {
                let mut c = underlay.clone();
                // Render base active layer cleanly once; floating pixels + upper layers draw on GPU at 120fps.
                if let Some(active) = self.project.active_layer_ref()
                    && active.visible
                    && let Some((_, cel)) = active.resolved_cel(self.project.active_frame)
                {
                    c.composite_over_with_mode(cel, active.opacity, None, active.blend_mode);
                }
                self.above_overlay_tex = self.project.render_above_active_overlay().map(|ov| {
                    let ov_img = egui::ColorImage::from_rgba_unmultiplied(
                        [ov.width() as usize, ov.height() as usize],
                        ov.as_bytes(),
                    );
                    ctx.load_texture("canvas_above_overlay", ov_img, tex_opts)
                });
                self.ensure_floating_gpu_textures(ctx, tex_opts);
                c
            } else {
                self.floating_tex = None;
                self.above_overlay_tex = None;
                self.floating_tex_dirty = false;
                self.project.render_composite(show_onion)
            };

            if let Some(modal) = &mut self.active_filter {
                let (preview, dirty_rect) = modal.render_preview(self.selection.as_ref());
                self.project.recomposite_region_with_active_override(
                    &underlay,
                    &mut composite,
                    dirty_rect,
                    &preview,
                );
                modal.preview_dirty = false;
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

        if let Some(modal) = &mut self.active_filter
            && modal.preview_dirty
        {
            modal.preview_dirty = false;
            let (preview, dirty_rect) = modal.render_preview(self.selection.as_ref());
            if let (Some(underlay), Some(composite), Some(tex)) = (
                &self.underlay_cache,
                &mut self.composite_cache,
                &mut self.canvas_texture,
            ) {
                self.project.recomposite_region_with_active_override(
                    underlay, composite, dirty_rect, &preview,
                );
                composite.write_region_rgba(dirty_rect, &mut self.patch_rgba);
                let patch = egui::ColorImage::from_rgba_unmultiplied(
                    [dirty_rect.width as usize, dirty_rect.height as usize],
                    &self.patch_rgba,
                );
                tex.set_partial(
                    [dirty_rect.x as usize, dirty_rect.y as usize],
                    patch,
                    tex_opts,
                );
            }
        }

        if self.xform_dirty {
            self.xform_dirty = false;
            if self.floating_transform.is_some() {
                self.ensure_floating_gpu_textures(ctx, tex_opts);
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
                    .fill(theme::bg_panel())
                    .inner_margin(egui::Margin::symmetric(8, 5))
                    .stroke(Stroke::new(1.0, theme::border_subtle())),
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
                                    .color(theme::text_primary()),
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
                    let can_filter = self.project.can_paint_layer(self.project.active_layer);
                    let filters_lbl = self.t(TextKey::FiltersMenu);
                    let filters_hint = self.t(TextKey::HintFilters);
                    let hsl_lbl = self.t(TextKey::FilterHsl);
                    let bc_lbl = self.t(TextKey::FilterBrightnessContrast);
                    let blur_lbl = self.t(TextKey::FilterGaussianBlur);
                    let inv_lbl = self.t(TextKey::FilterInvert);
                    let outl_lbl = self.t(TextKey::FilterAutoOutline);
                    ui.menu_button(filters_lbl, |ui| {
                        ui.add_enabled_ui(can_filter, |ui| {
                            if ui.button(hsl_lbl).clicked() {
                                self.open_filter_modal(FilterKind::Hsl);
                                ui.close();
                            }
                            if ui.button(bc_lbl).clicked() {
                                self.open_filter_modal(FilterKind::BrightnessContrast);
                                ui.close();
                            }
                            if ui.button(blur_lbl).clicked() {
                                self.open_filter_modal(FilterKind::GaussianBlur);
                                ui.close();
                            }
                            if ui.button(outl_lbl).clicked() {
                                self.open_filter_modal(FilterKind::AutoOutline);
                                ui.close();
                            }
                            ui.separator();
                            if ui.button(inv_lbl).clicked() {
                                if let Some(delta) = self.project.apply_filter_active_cel(
                                    FilterOp::InvertColors,
                                    self.selection.as_ref(),
                                ) {
                                    self.push_history(delta);
                                    self.invalidate_full_canvas();
                                }
                                ui.close();
                            }
                        });
                    })
                    .response
                    .on_hover_text(filters_hint);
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
                        .on_hover_text(self.t(TextKey::HintClearLayer))
                        .clicked()
                        && let Some(delta) = self.project.clear_active_cel()
                    {
                        self.push_history(delta);
                        self.invalidate_full_canvas();
                    }

                    ui.separator();

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        self.render_top_right_controls(ui);
                        let rem_w = ui.available_width().max(24.0);
                        ui.allocate_ui_with_layout(
                            Vec2::new(rem_w, 24.0),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                egui::ScrollArea::horizontal()
                                    .id_salt("top_tool_options_scroll")
                                    .scroll_bar_visibility(
                                        egui::scroll_area::ScrollBarVisibility::AlwaysHidden,
                                    )
                                    .show(ui, |ui| {
                                        self.render_top_tool_options(ui);
                                    });
                            },
                        );
                    });
                });
            });
    }

    fn render_top_tool_options(&mut self, ui: &mut egui::Ui) {
        match self.tool {
            ActiveTool::MoveTransform => {
                if self.floating_transform.is_some() {
                    let persp_lbl = self.t(TextKey::Perspective);
                    ui.toggle_value(&mut self.transform_perspective, persp_lbl)
                        .on_hover_text("Ctrl + Drag corner");
                    if ui
                        .add(
                            egui::Button::new(self.t(TextKey::CenterOnCanvas))
                                .min_size(Vec2::new(0.0, 22.0)),
                        )
                        .clicked()
                    {
                        self.center_floating_transform();
                    }
                    if ui
                        .add(
                            egui::Button::new(self.t(TextKey::FitToCanvas))
                                .min_size(Vec2::new(0.0, 22.0)),
                        )
                        .clicked()
                    {
                        self.fit_floating_transform_to_canvas();
                    }
                    ui.menu_button(self.t(TextKey::BrushOptionsLabel), |ui| {
                        if ui.button(self.t(TextKey::FlipHorizontal)).clicked()
                            && let Some(xform) = &mut self.floating_transform
                        {
                            xform.flip_x = !xform.flip_x;
                            self.xform_dirty = true;
                            ui.close();
                        }
                        if ui.button(self.t(TextKey::FlipVertical)).clicked()
                            && let Some(xform) = &mut self.floating_transform
                        {
                            xform.flip_y = !xform.flip_y;
                            self.xform_dirty = true;
                            ui.close();
                        }
                    });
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
            ActiveTool::RectSelect | ActiveTool::LassoSelect | ActiveTool::MagicWand => {
                if self.tool == ActiveTool::MagicWand {
                    let mut tol = f32::from(self.wand_tolerance);
                    let tol_txt = format!("{tol:.0}");
                    if scrub_bar(
                        ui,
                        Vec2::new(104.0, 22.0),
                        self.t(TextKey::Tolerance),
                        &tol_txt,
                        &mut tol,
                        0.0..=150.0,
                    ) {
                        self.wand_tolerance = tol.round().clamp(0.0, 255.0) as u8;
                    }
                    let contig_lbl = self.t(TextKey::Contiguous);
                    let all_lbl = self.t(TextKey::AllLayers);
                    ui.menu_button(self.t(TextKey::BrushOptionsLabel), |ui| {
                        ui.checkbox(&mut self.wand_contiguous, contig_lbl);
                        ui.checkbox(&mut self.wand_all_layers, all_lbl);
                    });
                }
                let has_sel = self.selection.is_some();
                let refine_lbl = self.t(TextKey::RefineLabel);
                let sel_all_lbl = self.t(TextKey::SelectAll);
                let inv_lbl = self.t(TextKey::InvertSelection);
                let alpha_lbl = self.t(TextKey::AlphaToSelection);
                let grow_lbl = self.t(TextKey::GrowSelection);
                let shrink_lbl = self.t(TextKey::ShrinkSelection);
                let feather_lbl = self.t(TextKey::FeatherSelection);
                let copy_lbl = self.t(TextKey::Copy);
                let cut_lbl = self.t(TextKey::Cut);
                let paste_lbl = self.t(TextKey::Paste);
                ui.menu_button(refine_lbl, |ui| {
                    if ui.button(sel_all_lbl).clicked() {
                        let sel = SelectionMask::from_rect(
                            0,
                            0,
                            self.project.width as i32 - 1,
                            self.project.height as i32 - 1,
                            self.project.width,
                            self.project.height,
                        );
                        self.set_selection(sel);
                        ui.close();
                    }
                    if ui.button(inv_lbl).clicked() {
                        self.invert_selection();
                        ui.close();
                    }
                    if ui.button(alpha_lbl).clicked() {
                        self.select_active_layer_alpha();
                        ui.close();
                    }
                    ui.separator();
                    ui.add_enabled_ui(has_sel, |ui| {
                        if ui.button(grow_lbl).clicked() {
                            self.grow_or_shrink_selection(2);
                            ui.close();
                        }
                        if ui.button(shrink_lbl).clicked() {
                            self.grow_or_shrink_selection(-2);
                            ui.close();
                        }
                        if ui.button(feather_lbl).clicked() {
                            self.feather_selection(3.0);
                            ui.close();
                        }
                        ui.separator();
                        if ui.button(copy_lbl).clicked() {
                            self.copy_selection();
                            ui.close();
                        }
                        if ui.button(cut_lbl).clicked() {
                            self.cut_selection();
                            ui.close();
                        }
                    });
                    if ui.button(paste_lbl).clicked() {
                        self.paste_clipboard();
                        ui.close();
                    }
                });
                if ui
                    .add_enabled(
                        has_sel,
                        egui::Button::new(self.t(TextKey::Deselect)).min_size(Vec2::new(0.0, 22.0)),
                    )
                    .clicked()
                {
                    self.clear_selection();
                }
            }
            ActiveTool::Brush | ActiveTool::Smudge | ActiveTool::Eraser | ActiveTool::Ruler => {
                if self.tool == ActiveTool::Smudge {
                    let sm_lbl = self.t(TextKey::Smudge);
                    let bl_lbl = self.t(TextKey::BlurBrush);
                    if ui
                        .selectable_label(!self.smudge_blur_mode, sm_lbl)
                        .clicked()
                    {
                        self.smudge_blur_mode = false;
                        self.brush.mode = BrushMode::Smudge;
                    }
                    if ui.selectable_label(self.smudge_blur_mode, bl_lbl).clicked() {
                        self.smudge_blur_mode = true;
                        self.brush.mode = BrushMode::Blur;
                    }
                }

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
                    Vec2::new(112.0, 22.0),
                    self.t(TextKey::BrushSize),
                    &size_txt,
                    &mut self.brush.size,
                    1.0..=96.0,
                );

                let opts_lbl = self.t(TextKey::BrushOptionsLabel);
                let hard_lbl = self.t(TextKey::Hardness);
                let stab_lbl = self.t(TextKey::Stabilizer);
                let stab_hint = self.t(TextKey::HintStabilizer);
                let p_hint = self.t(TextKey::HintPressure);
                let p_size_txt = self.t(TextKey::PressureSize);
                let p_op_txt = self.t(TextKey::PressureOpacity);
                let pix_label = self.t(TextKey::Pixelated);
                let pix_tip = self.t(TextKey::PixelatedTooltip);
                let pen_tab_lbl = self.t(TextKey::PenTab);
                let mut pen_changed = false;

                ui.menu_button(opts_lbl, |ui| {
                    ui.set_min_width(220.0);
                    let mut hard_pct = self.brush.hardness * 100.0;
                    if ui
                        .add(
                            egui::Slider::new(&mut hard_pct, 0.0..=100.0)
                                .text(hard_lbl)
                                .suffix("%"),
                        )
                        .changed()
                    {
                        self.brush.hardness = (hard_pct / 100.0).clamp(0.0, 1.0);
                    }
                    let mut stab_pct = self.brush.smoothing * 100.0;
                    if ui
                        .add(
                            egui::Slider::new(&mut stab_pct, 0.0..=90.0)
                                .text(stab_lbl)
                                .suffix("%"),
                        )
                        .on_hover_text(stab_hint)
                        .changed()
                    {
                        self.brush.smoothing = (stab_pct / 100.0).clamp(0.0, 0.9);
                    }

                    if self.tool == ActiveTool::Brush && !self.brush.pixelated {
                        ui.separator();
                        ui.label(
                            egui::RichText::new(self.t(TextKey::BrushTipLabel))
                                .size(11.5)
                                .color(theme::text_muted()),
                        );
                        ui.horizontal_wrapped(|ui| {
                            for tip in BrushTip::ALL {
                                let lbl = match tip {
                                    BrushTip::Round => self.t(TextKey::TipRound),
                                    BrushTip::Calligraphy => self.t(TextKey::TipCalligraphy),
                                    BrushTip::Chalk => self.t(TextKey::TipChalk),
                                    BrushTip::Splatter => self.t(TextKey::TipSplatter),
                                };
                                if ui.selectable_label(self.brush.tip == tip, lbl).clicked() {
                                    self.brush.tip = tip;
                                    if tip == BrushTip::Calligraphy
                                        && self.brush.tip_roundness > 0.8
                                    {
                                        self.brush.tip_roundness = 0.42;
                                    }
                                }
                            }
                        });
                        match self.brush.tip {
                            BrushTip::Calligraphy => {
                                let ang_lbl = self.t(TextKey::TipAngle);
                                ui.add(
                                    egui::Slider::new(&mut self.brush.tip_angle_deg, -90.0..=90.0)
                                        .text(ang_lbl)
                                        .suffix("°"),
                                );
                                let mut round_pct = self.brush.tip_roundness * 100.0;
                                if ui
                                    .add(
                                        egui::Slider::new(&mut round_pct, 15.0..=100.0)
                                            .text(self.t(TextKey::TipRoundness))
                                            .suffix("%"),
                                    )
                                    .changed()
                                {
                                    self.brush.tip_roundness = (round_pct / 100.0).clamp(0.15, 1.0);
                                }
                            }
                            BrushTip::Splatter => {
                                let mut sc_pct = self.brush.tip_scatter * 100.0;
                                if ui
                                    .add(
                                        egui::Slider::new(&mut sc_pct, 0.0..=100.0)
                                            .text(self.t(TextKey::TipScatter))
                                            .suffix("%"),
                                    )
                                    .changed()
                                {
                                    self.brush.tip_scatter = (sc_pct / 100.0).clamp(0.0, 1.0);
                                }
                            }
                            BrushTip::Round | BrushTip::Chalk => {}
                        }
                    }

                    if self.tool != ActiveTool::Smudge {
                        ui.separator();
                        ui.checkbox(&mut self.brush.pixelated, pix_label)
                            .on_hover_text(pix_tip);
                    }
                });

                let press_lbl = self.t(TextKey::PressureMenu);
                let p_hard_txt = self.t(TextKey::PressureHardness);
                let p_min_sz_lbl = self.t(TextKey::PressureMinSize);
                let p_min_op_lbl = self.t(TextKey::PressureMinOpacity);
                let p_curve_lbl = self.t(TextKey::PressureCurve);
                ui.menu_button(press_lbl, |ui| {
                    ui.set_min_width(228.0);
                    let p_txt = self.language.pressure_mode(self.brush.pressure_mode);
                    egui::ComboBox::from_id_salt("pressure_mode_quick")
                        .width(140.0)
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
                        })
                        .response
                        .on_hover_text(p_hint);
                    if self.brush.pressure_mode != PressureMode::Off {
                        ui.horizontal(|ui| {
                            pen_changed |= ui
                                .checkbox(&mut self.brush.pressure_size, p_size_txt)
                                .changed();
                            pen_changed |= ui
                                .checkbox(&mut self.brush.pressure_opacity, p_op_txt)
                                .changed();
                            pen_changed |= ui
                                .checkbox(&mut self.brush.pressure_hardness, p_hard_txt)
                                .changed();
                        });
                        if self.brush.pressure_size {
                            let mut pct = self.brush.pressure_min_size * 100.0;
                            if ui
                                .add(
                                    egui::Slider::new(&mut pct, 2.0..=100.0)
                                        .text(p_min_sz_lbl)
                                        .suffix("%"),
                                )
                                .changed()
                            {
                                self.brush.pressure_min_size = (pct / 100.0).clamp(0.02, 1.0);
                                pen_changed = true;
                            }
                        }
                        if self.brush.pressure_opacity {
                            let mut pct = self.brush.pressure_min_opacity * 100.0;
                            if ui
                                .add(
                                    egui::Slider::new(&mut pct, 2.0..=100.0)
                                        .text(p_min_op_lbl)
                                        .suffix("%"),
                                )
                                .changed()
                            {
                                self.brush.pressure_min_opacity = (pct / 100.0).clamp(0.02, 1.0);
                                pen_changed = true;
                            }
                        }
                        pen_changed |= ui
                            .add(
                                egui::Slider::new(&mut self.brush.pressure_gamma, 0.3..=2.5)
                                    .text(p_curve_lbl),
                            )
                            .changed();
                    }
                    ui.separator();
                    if ui.small_button(pen_tab_lbl).clicked() {
                        self.settings_tab = SettingsTab::Pen;
                        self.settings_open = true;
                        ui.close();
                    }
                })
                .response
                .on_hover_text(p_hint);
                if pen_changed {
                    self.save_config();
                }

                if self.tool != ActiveTool::Smudge {
                    let pix_short = self.t(TextKey::PixelatedShort);
                    ui.toggle_value(&mut self.brush.pixelated, pix_short)
                        .on_hover_text(pix_tip);
                }
            }
            ActiveTool::Shape => {
                let kinds = [
                    (ShapeKind::Rect, TextKey::ShapeRect),
                    (ShapeKind::Ellipse, TextKey::ShapeEllipse),
                    (ShapeKind::Polygon, TextKey::ShapePolygon),
                    (ShapeKind::Bezier, TextKey::ShapeBezier),
                ];
                for (kind, key) in kinds {
                    let resp = ui.selectable_label(self.shape_kind == kind, self.t(key));
                    let resp = if kind == ShapeKind::Bezier {
                        resp.on_hover_text(self.t(TextKey::HintShape))
                    } else {
                        resp
                    };
                    if resp.clicked() {
                        self.shape_kind = kind;
                        self.clear_active_shape();
                    }
                }
                let size_txt = format!("{:.0} px", self.brush.size);
                scrub_bar(
                    ui,
                    Vec2::new(112.0, 22.0),
                    self.t(TextKey::BrushSize),
                    &size_txt,
                    &mut self.brush.size,
                    1.0..=96.0,
                );
                let fill_lbl = self.t(TextKey::ShapeFill);
                let stroke_lbl = self.t(TextKey::ShapeStroke);
                let close_lbl = self.t(TextKey::ClosedPath);
                ui.menu_button(self.t(TextKey::BrushOptionsLabel), |ui| {
                    ui.checkbox(&mut self.shape_opts.fill, fill_lbl);
                    ui.checkbox(&mut self.shape_opts.stroke, stroke_lbl);
                    if self.shape_kind == ShapeKind::Bezier && self.bezier_nodes.len() >= 2 {
                        ui.separator();
                        ui.checkbox(&mut self.bezier_closed, close_lbl);
                    }
                });
                if self.has_pending_shape() {
                    if ui
                        .add(
                            egui::Button::new(self.t(TextKey::ConfirmEnter))
                                .selected(true)
                                .min_size(Vec2::new(0.0, 22.0)),
                        )
                        .clicked()
                    {
                        self.commit_active_shape();
                    }
                    if ui
                        .add(
                            egui::Button::new(self.t(TextKey::Cancel))
                                .min_size(Vec2::new(0.0, 22.0)),
                        )
                        .clicked()
                    {
                        self.clear_active_shape();
                    }
                }
            }
            ActiveTool::Gradient => {
                if ui
                    .selectable_label(
                        self.gradient_kind == GradientKind::Linear,
                        self.t(TextKey::GradientLinear),
                    )
                    .clicked()
                {
                    self.gradient_kind = GradientKind::Linear;
                }
                if ui
                    .selectable_label(
                        self.gradient_kind == GradientKind::Radial,
                        self.t(TextKey::GradientRadial),
                    )
                    .clicked()
                {
                    self.gradient_kind = GradientKind::Radial;
                }
                let tr_lbl = self.t(TextKey::GradientTransparent);
                ui.toggle_value(&mut self.gradient_transparent, tr_lbl);
            }
            ActiveTool::Bucket => {
                let mut tol = f32::from(self.bucket_tolerance);
                let tol_txt = format!("{:.0}", tol);
                if scrub_bar(
                    ui,
                    Vec2::new(112.0, 22.0),
                    self.t(TextKey::Tolerance),
                    &tol_txt,
                    &mut tol,
                    0.0..=150.0,
                ) {
                    self.bucket_tolerance = tol.round().clamp(0.0, 255.0) as u8;
                }
                let exp_lbl = self.t(TextKey::ExpandFill);
                let all_lbl = self.t(TextKey::AllLayers);
                ui.menu_button(self.t(TextKey::BrushOptionsLabel), |ui| {
                    ui.add(
                        egui::Slider::new(&mut self.bucket_expand, 0..=4)
                            .text(exp_lbl)
                            .suffix(" px"),
                    );
                    ui.checkbox(&mut self.bucket_all_layers, all_lbl);
                });
            }
            ActiveTool::Eyedropper => {
                ui.label(
                    egui::RichText::new(self.t(TextKey::Eyedropper))
                        .size(12.0)
                        .color(theme::text_muted()),
                );
            }
            ActiveTool::Text => {
                let font_lbl = self.t(TextKey::FontFamily).to_owned();
                let default_lbl = self.t(TextKey::DefaultFont).to_owned();
                let load_font_lbl = self.t(TextKey::LoadFont).to_owned();
                let search_font_hint = self.t(TextKey::SearchFontHint).to_owned();
                let current_name = if let Some(lid) = self.editing_text_layer_id
                    && let Some(td) = self
                        .project
                        .layers
                        .iter()
                        .find(|l| l.id == lid)
                        .and_then(|l| l.text_data.as_ref())
                {
                    td.font_name.clone()
                } else {
                    self.text_font_name.clone()
                };
                let shown_font = if current_name.is_empty() {
                    default_lbl.clone()
                } else {
                    let short: String = current_name.chars().take(16).collect();
                    if current_name.chars().count() > 16 {
                        format!("{short}…")
                    } else {
                        short
                    }
                };
                let mut picked_font: Option<String> = None;
                let mut browse_font = false;
                let font_entries: Vec<String> = self
                    .fonts
                    .entries()
                    .iter()
                    .map(|e| e.name.clone())
                    .collect();
                ui.menu_button(format!("{font_lbl}: {shown_font}"), |ui| {
                    ui.set_min_width(210.0);
                    ui.add(
                        egui::TextEdit::singleline(&mut self.font_search)
                            .hint_text(&search_font_hint)
                            .desired_width(196.0),
                    );
                    if ui.button(&load_font_lbl).clicked() {
                        browse_font = true;
                        ui.close();
                    }
                    ui.separator();
                    let query = self.font_search.trim().to_lowercase();
                    egui::ScrollArea::vertical()
                        .max_height(260.0)
                        .show(ui, |ui| {
                            if (query.is_empty() || default_lbl.to_lowercase().contains(&query))
                                && ui
                                    .selectable_label(current_name.is_empty(), &default_lbl)
                                    .clicked()
                            {
                                picked_font = Some(String::new());
                                ui.close();
                            }
                            for name in &font_entries {
                                if !query.is_empty() && !name.to_lowercase().contains(&query) {
                                    continue;
                                }
                                let selected = current_name.eq_ignore_ascii_case(name);
                                if ui.selectable_label(selected, name).clicked() {
                                    picked_font = Some(name.clone());
                                    ui.close();
                                }
                            }
                        });
                });
                if browse_font
                    && let Some(path) = rfd::FileDialog::new()
                        .add_filter("Font", &["ttf", "otf"])
                        .pick_file()
                    && let Some(loaded_name) = self.fonts.load_custom_font(&path)
                {
                    picked_font = Some(loaded_name);
                }
                if let Some(next_font) = picked_font {
                    self.text_font_name = next_font;
                    self.apply_text_style_to_active_layer();
                }

                let font_txt = format!("{:.0} px", self.text_font_size);
                if scrub_bar(
                    ui,
                    Vec2::new(124.0, 22.0),
                    self.t(TextKey::FontSize),
                    &font_txt,
                    &mut self.text_font_size,
                    10.0..=160.0,
                ) {
                    self.apply_text_style_to_active_layer();
                }
                if self.editing_text_layer_id.is_some()
                    && ui
                        .add(
                            egui::Button::new(self.t(TextKey::Apply))
                                .selected(true)
                                .min_size(Vec2::new(0.0, 22.0)),
                        )
                        .on_hover_text(self.t(TextKey::TextLayerHint))
                        .clicked()
                {
                    self.commit_active_text_edit();
                }
            }
        }
    }

    fn render_top_right_controls(&mut self, ui: &mut egui::Ui) {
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
        | updater::UpdateStatus::ReadyToRestart { tag, .. } = self.updater.snapshot()
            && ui
                .add(
                    egui::Button::new(
                        egui::RichText::new(format!("↑ {tag}"))
                            .size(11.0)
                            .color(Color32::WHITE),
                    )
                    .fill(theme::accent())
                    .min_size(Vec2::new(0.0, 22.0)),
                )
                .on_hover_text(self.t(TextKey::UpdateAvailable))
                .clicked()
        {
            self.settings_tab = SettingsTab::General;
            self.settings_open = true;
        }

        if ui
            .add(egui::Button::new(self.language.code()).min_size(Vec2::new(42.0, 22.0)))
            .on_hover_text(self.t(TextKey::Language))
            .clicked()
        {
            self.language = self.language.toggle();
            self.save_config();
        }

        let mut layout_changed = false;
        let layout_lbl = self.t(TextKey::LayoutMenu);
        let anim_lbl = self.t(TextKey::AnimationTools);
        let tool_lbl = self.t(TextKey::ShowToolDock);
        let right_lbl = self.t(TextKey::ShowRightDock);
        let color_lbl = self.t(TextKey::ShowColorPanel);
        let layers_lbl = self.t(TextKey::ShowLayersPanel);
        let presets_lbl = self.t(TextKey::ShowPresetsPanel);
        let status_lbl = self.t(TextKey::ShowStatusBar);
        let ref_panel_lbl = self.t(TextKey::ShowReferencePanel);
        let hist_panel_lbl = self.t(TextKey::ShowHistoryPanel);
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
            layout_changed |= ui
                .checkbox(&mut self.layout.show_reference_panel, ref_panel_lbl)
                .changed();
            layout_changed |= ui
                .checkbox(&mut self.layout.show_history_panel, hist_panel_lbl)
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
        let hist_tip = self.t(TextKey::HistoryPanel);
        if icon_button(
            ui,
            IconKind::History,
            22.0,
            self.layout.show_history_panel,
            true,
            hist_tip,
        )
        .clicked()
        {
            self.layout.show_history_panel = !self.layout.show_history_panel;
            self.save_config();
        }

        let ref_tip = self.t(TextKey::ReferencePanel);
        if icon_button(
            ui,
            IconKind::Reference,
            22.0,
            self.layout.show_reference_panel,
            true,
            ref_tip,
        )
        .clicked()
        {
            self.layout.show_reference_panel = !self.layout.show_reference_panel;
            self.save_config();
        }

        let mirror_view_tip = self.t(TextKey::HintMirrorView);
        if icon_button(
            ui,
            IconKind::FlipView,
            22.0,
            self.view_mirror_x,
            true,
            mirror_view_tip,
        )
        .clicked()
        {
            self.view_mirror_x = !self.view_mirror_x;
        }

        let rotated = self.view_rotation_rad.abs() > 0.005;
        let rot_tip = self.t(TextKey::HintRotateView);
        if icon_button(ui, IconKind::RotateReset, 22.0, rotated, true, rot_tip).clicked() {
            self.view_rotation_rad = 0.0;
        }
        if rotated {
            let deg = self.view_rotation_rad.to_degrees().round();
            if ui
                .small_button(format!("{deg:.0}°"))
                .on_hover_text(self.t(TextKey::ResetRotation))
                .clicked()
            {
                self.view_rotation_rad = 0.0;
            }
        }

        let fit_tip = self.t(TextKey::ResetView);
        if icon_button(ui, IconKind::FitView, 22.0, false, true, fit_tip).clicked() {
            self.zoom = 1.0;
            self.pan = Vec2::ZERO;
            self.view_rotation_rad = 0.0;
            self.last_tex_nearest = false;
            self.full_rebuild_needed = true;
        }

        if self.layout.animation_enabled {
            let onion_tip = self.t(TextKey::HintOnionSkin);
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

        let my_tip = self.t(TextKey::HintMirrorY);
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

        let mx_tip = self.t(TextKey::HintMirrorX);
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

        let sym_active = self.project.symmetry.mirror_x
            || self.project.symmetry.mirror_y
            || self.project.symmetry.radial_segments > 1;
        let sym_moved = (self.project.symmetry.center_x - 0.5).abs() > 0.002
            || (self.project.symmetry.center_y - 0.5).abs() > 0.002;
        if sym_active
            && sym_moved
            && ui
                .small_button(self.t(TextKey::ResetSymmetry))
                .on_hover_text(self.t(TextKey::HintGuides))
                .clicked()
        {
            self.project.symmetry.center_x = 0.5;
            self.project.symmetry.center_y = 0.5;
        }

        let guides_lbl = self.t(TextKey::GuidesMenu);
        let guides_hint = self.t(TextKey::HintGuides);
        let radial_lbl = self.t(TextKey::RadialSymmetry);
        let kaleid_lbl = self.t(TextKey::Kaleidoscope);
        let sym_axis_lbl = self.t(TextKey::SymmetryCenter);
        let reset_sym_lbl = self.t(TextKey::ResetSymmetry);
        let px_grid_lbl = self.t(TextKey::PixelGrid);
        let persp_guide_lbl = self.t(TextKey::PerspectiveGuide);
        ui.menu_button(guides_lbl, |ui| {
            ui.horizontal(|ui| {
                ui.label(radial_lbl);
                ui.add(
                    egui::Slider::new(&mut self.project.symmetry.radial_segments, 1..=16)
                        .step_by(1.0),
                );
            });
            ui.add_enabled(
                self.project.symmetry.radial_segments > 1,
                egui::Checkbox::new(&mut self.project.symmetry.kaleidoscope, kaleid_lbl),
            );
            ui.separator();
            ui.label(sym_axis_lbl);
            let wf = self.project.width.max(1) as f32;
            let hf = self.project.height.max(1) as f32;
            let mut px_x = (self.project.symmetry.center_x * wf).round();
            let mut px_y = (self.project.symmetry.center_y * hf).round();
            ui.horizontal(|ui| {
                ui.label("X:");
                if ui
                    .add(
                        egui::DragValue::new(&mut px_x)
                            .speed(1.0)
                            .range(-wf * 0.5..=wf * 1.5)
                            .suffix(" px"),
                    )
                    .changed()
                {
                    self.project.symmetry.center_x = (px_x / wf).clamp(-0.5, 1.5);
                }
                ui.label("Y:");
                if ui
                    .add(
                        egui::DragValue::new(&mut px_y)
                            .speed(1.0)
                            .range(-hf * 0.5..=hf * 1.5)
                            .suffix(" px"),
                    )
                    .changed()
                {
                    self.project.symmetry.center_y = (px_y / hf).clamp(-0.5, 1.5);
                }
            });
            if ui.small_button(reset_sym_lbl).clicked() {
                self.project.symmetry.center_x = 0.5;
                self.project.symmetry.center_y = 0.5;
            }
            ui.separator();
            ui.checkbox(&mut self.pixel_grid_enabled, px_grid_lbl);
            ui.separator();
            ui.label(persp_guide_lbl);
            ui.horizontal(|ui| {
                for (pts, label) in [(0u8, "Off"), (1, "1 Pt"), (2, "2 Pt"), (3, "3 Pt")] {
                    ui.selectable_value(&mut self.perspective_points_count, pts, label);
                }
            });
            if self.perspective_points_count > 0 {
                ui.checkbox(&mut self.perspective_snap, "Snap");
                if ui.small_button(self.t(TextKey::ResetDefaults)).clicked() {
                    let w = self.project.width as f32;
                    let h = self.project.height as f32;
                    self.perspective_vps = [
                        Pos2::new(w * 0.18, h * 0.5),
                        Pos2::new(w * 0.82, h * 0.5),
                        Pos2::new(w * 0.5, -h * 0.3),
                    ];
                }
            }
        })
        .response
        .on_hover_text(guides_hint);
    }

    fn render_tab_strip(&mut self, ui: &mut egui::Ui) {
        let untitled = self.t(TextKey::UntitledTab).to_owned();
        let new_tab_tip = self.t(TextKey::NewTab).to_owned();
        let close_tab_tip = self.t(TextKey::CloseTab).to_owned();
        let tab_count = self.tabs.len();

        let titles: Vec<String> = (0..tab_count)
            .map(|i| {
                if i == self.active_tab_idx {
                    tabs::DocumentTab::format_title(
                        self.current_project_path.as_ref(),
                        self.has_unsaved_changes,
                        &untitled,
                        i + 1,
                    )
                } else {
                    tabs::DocumentTab::format_title(
                        self.tabs[i].current_project_path.as_ref(),
                        self.tabs[i].has_unsaved_changes,
                        &untitled,
                        i + 1,
                    )
                }
            })
            .collect();

        let mut switch_to: Option<usize> = None;
        let mut close_idx: Option<usize> = None;
        let mut add_new = false;

        egui::Panel::top("document_tabs")
            .exact_size(24.0)
            .frame(
                egui::Frame::NONE
                    .fill(theme::bg_panel_dark())
                    .inner_margin(egui::Margin::symmetric(8, 2))
                    .stroke(Stroke::new(1.0, theme::border_subtle())),
            )
            .show(ui, |ui| {
                egui::ScrollArea::horizontal()
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            for (i, title) in titles.iter().enumerate() {
                                let active = i == self.active_tab_idx;
                                let fill = if active {
                                    theme::bg_panel()
                                } else {
                                    Color32::from_rgb(28, 31, 38)
                                };
                                let border = if active {
                                    theme::accent()
                                } else {
                                    theme::border_subtle()
                                };
                                egui::Frame::NONE
                                    .fill(fill)
                                    .stroke(Stroke::new(1.0, border))
                                    .corner_radius(egui::CornerRadius::same(3))
                                    .inner_margin(egui::Margin::symmetric(7, 2))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 4.0;
                                            let lbl_col = if active {
                                                theme::text_primary()
                                            } else {
                                                theme::text_muted()
                                            };
                                            if ui
                                                .add(
                                                    egui::Button::new(
                                                        egui::RichText::new(title)
                                                            .size(11.0)
                                                            .color(lbl_col),
                                                    )
                                                    .frame(false),
                                                )
                                                .clicked()
                                            {
                                                switch_to = Some(i);
                                            }
                                            if tab_count > 1
                                                && ui
                                                    .add(
                                                        egui::Button::new(
                                                            egui::RichText::new("×")
                                                                .size(11.5)
                                                                .color(theme::text_muted()),
                                                        )
                                                        .frame(false),
                                                    )
                                                    .on_hover_text(&close_tab_tip)
                                                    .clicked()
                                            {
                                                close_idx = Some(i);
                                            }
                                        });
                                    });
                            }

                            if ui
                                .add(
                                    egui::Button::new(
                                        egui::RichText::new("+")
                                            .size(12.5)
                                            .color(theme::text_primary()),
                                    )
                                    .min_size(Vec2::new(22.0, 18.0)),
                                )
                                .on_hover_text(new_tab_tip)
                                .clicked()
                            {
                                add_new = true;
                            }
                        });
                    });
            });

        if let Some(idx) = close_idx {
            self.close_tab(idx);
        } else if let Some(idx) = switch_to {
            self.switch_to_tab(idx);
        } else if add_new {
            self.create_blank_new_tab();
        }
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
                    .fill(theme::bg_panel())
                    .inner_margin(egui::Margin::same(0))
                    .stroke(Stroke::new(1.0, theme::border_subtle())),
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
                            theme::accent()
                        } else {
                            theme::border_subtle()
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
                                (ActiveTool::MoveTransform, IconKind::Move, TextKey::HintMove),
                                (
                                    ActiveTool::RectSelect,
                                    IconKind::RectSelect,
                                    TextKey::HintRectSelect,
                                ),
                                (ActiveTool::LassoSelect, IconKind::Lasso, TextKey::HintLasso),
                                (
                                    ActiveTool::MagicWand,
                                    IconKind::MagicWand,
                                    TextKey::HintMagicWand,
                                ),
                                (ActiveTool::Brush, IconKind::Brush, TextKey::HintBrush),
                                (ActiveTool::Smudge, IconKind::Smudge, TextKey::HintSmudge),
                                (ActiveTool::Eraser, IconKind::Eraser, TextKey::HintEraser),
                                (ActiveTool::Bucket, IconKind::Bucket, TextKey::HintBucket),
                                (
                                    ActiveTool::Gradient,
                                    IconKind::Gradient,
                                    TextKey::HintGradient,
                                ),
                                (ActiveTool::Shape, IconKind::Shape, TextKey::HintShape),
                                (ActiveTool::Ruler, IconKind::Ruler, TextKey::HintRuler),
                                (ActiveTool::Text, IconKind::Text, TextKey::HintTextTool),
                                (
                                    ActiveTool::Eyedropper,
                                    IconKind::Eyedropper,
                                    TextKey::HintEyedropper,
                                ),
                            ];
                            for (idx, (tool, icon, hint_key)) in tools.iter().enumerate() {
                                if idx == 4 {
                                    ui.separator();
                                }
                                let tip = self.t(*hint_key);
                                if icon_button(ui, *icon, 32.0, self.tool == *tool, true, tip)
                                    .clicked()
                                {
                                    self.select_tool(*tool);
                                }
                                ui.add_space(2.0);
                            }

                            ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
                                ui.add_space(4.0);
                                let swap_tip = self.t(TextKey::HintSwapColors);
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
                                    Stroke::new(1.0, theme::border_subtle()),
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
                    .fill(theme::bg_panel_dark())
                    .inner_margin(egui::Margin::symmetric(10, 3))
                    .stroke(Stroke::new(1.0, theme::border_subtle())),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let tool_name = match self.tool {
                        ActiveTool::MoveTransform => self.t(TextKey::MoveTransform),
                        ActiveTool::RectSelect => self.t(TextKey::RectSelect),
                        ActiveTool::LassoSelect => self.t(TextKey::LassoSelect),
                        ActiveTool::MagicWand => self.t(TextKey::MagicWand),
                        ActiveTool::Brush => self.t(TextKey::Brush),
                        ActiveTool::Smudge => {
                            if self.smudge_blur_mode {
                                self.t(TextKey::BlurBrush)
                            } else {
                                self.t(TextKey::Smudge)
                            }
                        }
                        ActiveTool::Eraser => self.t(TextKey::Eraser),
                        ActiveTool::Bucket => self.t(TextKey::Bucket),
                        ActiveTool::Gradient => self.t(TextKey::GradientTool),
                        ActiveTool::Shape => self.t(TextKey::ShapeTool),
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
                        .color(theme::text_muted()),
                    );
                    ui.separator();
                    ui.label(
                        egui::RichText::new(format!(
                            "{} × {} px",
                            self.project.width, self.project.height
                        ))
                        .size(11.0)
                        .color(theme::text_muted()),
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
                            .color(theme::text_muted()),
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
                                .color(theme::text_primary()),
                        );
                    } else if self.has_unsaved_changes {
                        ui.separator();
                        ui.label(egui::RichText::new("*").size(11.0).color(theme::accent()));
                    }
                    if let Some((msg, is_err)) = self.status_notice.clone() {
                        ui.separator();
                        let col = if is_err {
                            Color32::from_rgb(235, 110, 110)
                        } else {
                            theme::accent()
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
                            self.view_rotation_rad = 0.0;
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
                                .color(theme::text_primary()),
                        );
                        if ui.small_button("−").clicked() {
                            self.apply_zoom_at(self.zoom * 0.8, self.last_viewport_center);
                        }
                        if self.view_rotation_rad.abs() > 0.005 {
                            ui.separator();
                            let deg = self.view_rotation_rad.to_degrees().round();
                            if ui
                                .small_button(format!("{deg:.0}°"))
                                .on_hover_text(self.t(TextKey::ResetRotation))
                                .clicked()
                            {
                                self.view_rotation_rad = 0.0;
                            }
                        }
                    });
                });
            });
    }

    fn render_canvas_viewport(&mut self, ui: &mut egui::Ui) {
        let mut text_popover_geom: Option<ViewportTransform> = None;

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(theme::bg_canvas_surround()))
            .show(ui, |ui| {
                let available = ui.available_size();
                let (viewport_rect, response) =
                    ui.allocate_exact_size(available, Sense::click_and_drag());
                ui.painter()
                    .rect_filled(viewport_rect, 0.0, theme::bg_canvas_surround());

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

                let text_busy = self.editing_text_layer_id.is_some()
                    || self.text_anchor.is_some()
                    || ui.ctx().egui_wants_keyboard_input();
                let (ctrl_held, shift_held, space_held, r_held, scroll_y) = ui.input(|i| {
                    (
                        i.modifiers.ctrl || i.modifiers.mac_cmd,
                        i.modifiers.shift,
                        i.key_down(egui::Key::Space),
                        !text_busy && i.key_down(egui::Key::R),
                        i.smooth_scroll_delta.y,
                    )
                });

                // Cursor-anchored scroll zoom
                if response.hovered() && scroll_y.abs() > 0.01 {
                    let anchor = response.hover_pos().unwrap_or(viewport_rect.center());
                    let factor = 1.003_f32.powf(scroll_y).clamp(0.7, 1.4);
                    self.apply_zoom_at(self.zoom * factor, anchor);
                }

                // Free viewport rotation (Shift+Middle-Drag or R+Drag) and Krita-style scrub zoom/pan
                let rotating = (shift_held && response.dragged_by(egui::PointerButton::Middle))
                    || (r_held && response.dragged_by(egui::PointerButton::Primary));
                let scrub_zooming = !rotating
                    && ctrl_held
                    && (response.dragged_by(egui::PointerButton::Middle)
                        || (space_held && response.dragged_by(egui::PointerButton::Primary)));

                if rotating {
                    self.scrub_zoom_anchor = None;
                    if let Some(pos) = response.interact_pointer_pos() {
                        let prev = self.scrub_rotate_anchor.replace(pos);
                        if let Some(prev_pos) = prev {
                            let pivot = viewport_rect.center() + self.pan;
                            let v0 = prev_pos - pivot;
                            let v1 = pos - pivot;
                            let delta = if v0.length_sq() > 225.0 && v1.length_sq() > 225.0 {
                                (v0.x * v1.y - v0.y * v1.x).atan2(v0.x * v1.x + v0.y * v1.y)
                            } else {
                                response.drag_delta().x * 0.008
                            };
                            self.view_rotation_rad =
                                (self.view_rotation_rad + delta + std::f32::consts::PI)
                                    .rem_euclid(std::f32::consts::TAU)
                                    - std::f32::consts::PI;
                        }
                    }
                } else {
                    self.scrub_rotate_anchor = None;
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
                }

                // Softly keep canvas reachable inside viewport
                let scale = base_scale * self.zoom;
                self.last_canvas_scale = scale;
                let max_pan_x = canvas_w * scale * 0.55 + available.x * 0.4;
                let max_pan_y = canvas_h * scale * 0.55 + available.y * 0.4;
                self.pan.x = self.pan.x.clamp(-max_pan_x, max_pan_x);
                self.pan.y = self.pan.y.clamp(-max_pan_y, max_pan_y);

                let vp = ViewportTransform::new(
                    viewport_rect.center() + self.pan,
                    canvas_w,
                    canvas_h,
                    scale,
                    self.view_rotation_rad,
                    self.view_mirror_x,
                );
                text_popover_geom = Some(vp);

                let to_screen = |cp: Pos2| -> Pos2 { vp.to_screen(cp) };
                let corners_screen = vp.corners_screen();
                let shadow_pts: Vec<Pos2> = corners_screen
                    .iter()
                    .map(|p| *p + Vec2::new(0.0, 3.0))
                    .collect();
                ui.painter().add(egui::Shape::convex_polygon(
                    shadow_pts,
                    Color32::from_rgba_unmultiplied(0, 0, 0, 90),
                    Stroke::NONE,
                ));

                if let Some(tex) = &self.canvas_texture {
                    paint_canvas_quad(ui.painter(), tex.id(), &corners_screen, Color32::WHITE);
                }

                // 120fps GPU floating transform mesh + optional upper-layers overlay
                let active_vis = self.project.active_layer_ref().is_none_or(|l| l.visible);
                let active_opacity = self
                    .project
                    .active_layer_ref()
                    .map_or(1.0, |l| l.opacity.clamp(0.0, 1.0));
                if active_vis
                    && active_opacity > 0.0
                    && let (Some(xform), Some(ftex)) =
                        (&self.floating_transform, &self.floating_tex)
                {
                    let grid = if xform.has_perspective() { 8 } else { 1 };
                    let verts = xform.gpu_mesh_vertices(grid, grid);
                    let mut mesh = egui::Mesh::with_texture(ftex.id());
                    let alpha = (active_opacity * 255.0).round().clamp(0.0, 255.0) as u8;
                    let tint = Color32::from_rgba_unmultiplied(255, 255, 255, alpha);
                    for ((cx, cy), (u, v)) in verts {
                        mesh.vertices.push(egui::epaint::Vertex {
                            pos: to_screen(Pos2::new(cx, cy)),
                            uv: Pos2::new(u, v),
                            color: tint,
                        });
                    }
                    let stride = grid + 1;
                    for r in 0..grid {
                        for c in 0..grid {
                            let i0 = (r * stride + c) as u32;
                            let i1 = i0 + 1;
                            let i2 = i0 + stride as u32 + 1;
                            let i3 = i0 + stride as u32;
                            mesh.indices.extend_from_slice(&[i0, i1, i2, i0, i2, i3]);
                        }
                    }
                    ui.painter_at(viewport_rect).add(egui::Shape::mesh(mesh));
                }

                if let Some(ov_tex) = &self.above_overlay_tex {
                    paint_canvas_quad(ui.painter(), ov_tex.id(), &corners_screen, Color32::WHITE);
                }

                ui.painter().add(egui::Shape::closed_line(
                    corners_screen.to_vec(),
                    Stroke::new(1.0, Color32::from_rgb(14, 16, 20)),
                ));

                // Right-click opens Krita-style Quick Pop-Up Palette
                if response.secondary_clicked()
                    && let Some(pos) = response.interact_pointer_pos()
                {
                    self.quick_popup_pos = Some(pos);
                }

                if !space_held && !r_held && self.quick_popup_pos.is_none() {
                    self.handle_canvas_tool_input(ui, &response, vp);
                }

                // Pixel grid overlay when zoomed in closely
                if self.pixel_grid_enabled && scale >= 4.0 {
                    let vis_corners = [
                        vp.to_canvas(viewport_rect.left_top()),
                        vp.to_canvas(viewport_rect.right_top()),
                        vp.to_canvas(viewport_rect.right_bottom()),
                        vp.to_canvas(viewport_rect.left_bottom()),
                    ];
                    let min_cx = vis_corners
                        .iter()
                        .map(|p| p.x)
                        .fold(f32::INFINITY, f32::min);
                    let max_cx = vis_corners
                        .iter()
                        .map(|p| p.x)
                        .fold(f32::NEG_INFINITY, f32::max);
                    let min_cy = vis_corners
                        .iter()
                        .map(|p| p.y)
                        .fold(f32::INFINITY, f32::min);
                    let max_cy = vis_corners
                        .iter()
                        .map(|p| p.y)
                        .fold(f32::NEG_INFINITY, f32::max);
                    let x_start = min_cx.floor().clamp(0.0, canvas_w) as i32;
                    let x_end = max_cx.ceil().clamp(0.0, canvas_w) as i32;
                    let y_start = min_cy.floor().clamp(0.0, canvas_h) as i32;
                    let y_end = max_cy.ceil().clamp(0.0, canvas_h) as i32;
                    let grid_alpha = ((scale - 3.0) * 6.0).clamp(16.0, 56.0) as u8;
                    let grid_stroke = Stroke::new(
                        1.0,
                        Color32::from_rgba_unmultiplied(128, 128, 128, grid_alpha),
                    );
                    let clipped = ui.painter_at(viewport_rect);
                    for gx in x_start..=x_end {
                        clipped.line_segment(
                            [
                                to_screen(Pos2::new(gx as f32, y_start as f32)),
                                to_screen(Pos2::new(gx as f32, y_end as f32)),
                            ],
                            grid_stroke,
                        );
                    }
                    for gy in y_start..=y_end {
                        clipped.line_segment(
                            [
                                to_screen(Pos2::new(x_start as f32, gy as f32)),
                                to_screen(Pos2::new(x_end as f32, gy as f32)),
                            ],
                            grid_stroke,
                        );
                    }
                }

                // Symmetry guide axes anchored at editable (center_x, center_y)
                let sym = self.project.symmetry;
                let sym_any = sym.mirror_x || sym.mirror_y || sym.radial_segments > 1;
                if sym_any {
                    let sym_cx = canvas_w * sym.center_x;
                    let sym_cy = canvas_h * sym.center_y;
                    let sym_origin = to_screen(Pos2::new(sym_cx, sym_cy));
                    if sym.mirror_x {
                        ui.painter().add(egui::Shape::dashed_line(
                            &[
                                to_screen(Pos2::new(sym_cx, 0.0)),
                                to_screen(Pos2::new(sym_cx, canvas_h)),
                            ],
                            Stroke::new(1.0, Color32::from_rgba_unmultiplied(61, 174, 233, 130)),
                            6.0,
                            4.0,
                        ));
                    }
                    if sym.mirror_y {
                        ui.painter().add(egui::Shape::dashed_line(
                            &[
                                to_screen(Pos2::new(0.0, sym_cy)),
                                to_screen(Pos2::new(canvas_w, sym_cy)),
                            ],
                            Stroke::new(1.0, Color32::from_rgba_unmultiplied(61, 174, 233, 130)),
                            6.0,
                            4.0,
                        ));
                    }
                    if sym.radial_segments > 1 {
                        let segs = sym.radial_segments;
                        let radius = canvas_w.hypot(canvas_h) * scale * 0.55;
                        let step = std::f32::consts::TAU / segs as f32;
                        for i in 0..segs {
                            let angle = i as f32 * step + self.view_rotation_rad;
                            let end = sym_origin + Vec2::new(angle.cos(), angle.sin()) * radius;
                            ui.painter().add(egui::Shape::dashed_line(
                                &[sym_origin, end],
                                Stroke::new(
                                    1.0,
                                    Color32::from_rgba_unmultiplied(61, 174, 233, 120),
                                ),
                                5.0,
                                4.0,
                            ));
                            if sym.kaleidoscope {
                                let half_angle = angle + step * 0.5;
                                let end2 = sym_origin
                                    + Vec2::new(half_angle.cos(), half_angle.sin()) * radius;
                                ui.painter().add(egui::Shape::dashed_line(
                                    &[sym_origin, end2],
                                    Stroke::new(
                                        1.0,
                                        Color32::from_rgba_unmultiplied(120, 215, 250, 72),
                                    ),
                                    3.0,
                                    5.0,
                                ));
                            }
                        }
                    }
                    // Draggable Symmetry Axis Center knob
                    ui.painter().circle(
                        sym_origin,
                        6.0,
                        Color32::from_rgba_unmultiplied(24, 28, 36, 215),
                        Stroke::new(1.6, theme::accent()),
                    );
                    ui.painter().line_segment(
                        [
                            sym_origin - Vec2::new(3.5, 0.0),
                            sym_origin + Vec2::new(3.5, 0.0),
                        ],
                        Stroke::new(1.2, theme::accent()),
                    );
                    ui.painter().line_segment(
                        [
                            sym_origin - Vec2::new(0.0, 3.5),
                            sym_origin + Vec2::new(0.0, 3.5),
                        ],
                        Stroke::new(1.2, theme::accent()),
                    );
                }

                // Perspective guide vanishing points & live sightlines
                if self.perspective_points_count > 0 {
                    let vp_cols = [
                        Color32::from_rgb(245, 165, 65),
                        Color32::from_rgb(100, 210, 245),
                        Color32::from_rgb(185, 135, 245),
                    ];
                    let count = usize::from(self.perspective_points_count).min(3);
                    let screen_vps: Vec<Pos2> = (0..count)
                        .map(|i| to_screen(self.perspective_vps[i]))
                        .collect();
                    if count >= 2 {
                        ui.painter().add(egui::Shape::dashed_line(
                            &[screen_vps[0], screen_vps[1]],
                            Stroke::new(1.0, Color32::from_rgba_unmultiplied(245, 195, 95, 120)),
                            6.0,
                            5.0,
                        ));
                    }
                    let ray_target = response.hover_pos().filter(|p| vp.contains_screen(*p));
                    let diag = canvas_w.hypot(canvas_h) * scale * 1.4;
                    for (idx, &svp) in screen_vps.iter().enumerate() {
                        let col = vp_cols[idx];
                        if let Some(target) = ray_target {
                            let d = target - svp;
                            if d.length_sq() > 4.0 {
                                let dir = d.normalized();
                                ui.painter().line_segment(
                                    [svp, svp + dir * diag],
                                    Stroke::new(1.0, col.gamma_multiply(0.38)),
                                );
                            }
                        }
                        ui.painter().circle(
                            svp,
                            6.0,
                            Color32::from_rgba_unmultiplied(25, 28, 34, 210),
                            Stroke::new(1.6, col),
                        );
                        ui.painter().line_segment(
                            [svp - Vec2::new(4.0, 0.0), svp + Vec2::new(4.0, 0.0)],
                            Stroke::new(1.2, col),
                        );
                        ui.painter().line_segment(
                            [svp - Vec2::new(0.0, 4.0), svp + Vec2::new(0.0, 4.0)],
                            Stroke::new(1.2, col),
                        );
                    }
                }

                // Animated Marching Ants selection outline
                if !self.selection_segments.is_empty() {
                    let phase = (ui.input(|i| i.time) * 28.0) as f32;
                    paint_marching_ants(ui.painter(), &self.selection_segments, &to_screen, phase);
                    ui.ctx().request_repaint_after(Duration::from_millis(80));
                }

                // Live marquee / lasso preview while dragging
                if let (Some(a), Some(b)) = (self.rect_select_anchor, self.rect_select_current)
                    && (b.x - a.x).abs() > 0.5
                    && (b.y - a.y).abs() > 0.5
                {
                    let poly = vec![
                        to_screen(Pos2::new(a.x, a.y)),
                        to_screen(Pos2::new(b.x, a.y)),
                        to_screen(Pos2::new(b.x, b.y)),
                        to_screen(Pos2::new(a.x, b.y)),
                    ];
                    ui.painter().add(egui::Shape::convex_polygon(
                        poly.clone(),
                        Color32::from_rgba_unmultiplied(61, 174, 233, 28),
                        Stroke::NONE,
                    ));
                    ui.painter().add(egui::Shape::closed_line(
                        poly,
                        Stroke::new(1.0, theme::accent()),
                    ));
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

                // Floating transform bounding box + corner, edge, perspective, and rotation handles
                if let Some(xform) = &self.floating_transform {
                    let corners = xform.corners().map(|(x, y)| to_screen(Pos2::new(x, y)));
                    let box_col = if self.transform_perspective || xform.has_perspective() {
                        Color32::from_rgb(235, 145, 70)
                    } else {
                        theme::accent()
                    };
                    ui.painter().add(egui::Shape::closed_line(
                        corners.to_vec(),
                        Stroke::new(1.2, box_col),
                    ));
                    let edges = [
                        corners[0].lerp(corners[1], 0.5),
                        corners[1].lerp(corners[2], 0.5),
                        corners[2].lerp(corners[3], 0.5),
                        corners[3].lerp(corners[0], 0.5),
                    ];
                    let top_mid = edges[0];
                    let (cx, cy) = xform.center();
                    let center_screen = to_screen(Pos2::new(cx, cy));
                    let up_raw = top_mid - center_screen;
                    let up_dir = if up_raw.length_sq() > 1e-4 {
                        up_raw.normalized()
                    } else {
                        Vec2::new(0.0, -1.0)
                    };
                    let rot_knob = top_mid + up_dir * 20.0;
                    ui.painter()
                        .line_segment([top_mid, rot_knob], Stroke::new(1.2, box_col));
                    ui.painter()
                        .circle(rot_knob, 4.5, Color32::WHITE, Stroke::new(1.2, box_col));
                    if !xform.has_perspective() {
                        for e in edges {
                            ui.painter().rect(
                                Rect::from_center_size(e, Vec2::splat(6.0)),
                                1.0,
                                Color32::WHITE,
                                Stroke::new(1.1, box_col),
                                egui::StrokeKind::Outside,
                            );
                        }
                    }
                    for c in corners {
                        ui.painter().rect(
                            Rect::from_center_size(c, Vec2::splat(7.5)),
                            1.0,
                            Color32::WHITE,
                            Stroke::new(1.3, box_col),
                            egui::StrokeKind::Outside,
                        );
                    }
                }

                if let (Some(a), Some(b)) = (self.ruler_anchor, self.ruler_current) {
                    ui.painter().line_segment(
                        [to_screen(a), to_screen(b)],
                        Stroke::new(1.5, theme::accent()),
                    );
                }

                // Live Shape tool preview (Rect, Ellipse, Polygon, Cubic Bezier)
                if let Some((a, b)) = self.shape_drag {
                    match self.shape_kind {
                        ShapeKind::Rect => {
                            if (b.x - a.x).abs() > 0.5 && (b.y - a.y).abs() > 0.5 {
                                let poly = vec![
                                    to_screen(Pos2::new(a.x, a.y)),
                                    to_screen(Pos2::new(b.x, a.y)),
                                    to_screen(Pos2::new(b.x, b.y)),
                                    to_screen(Pos2::new(a.x, b.y)),
                                ];
                                if self.shape_opts.fill {
                                    ui.painter().add(egui::Shape::convex_polygon(
                                        poly.clone(),
                                        Color32::from_rgba_unmultiplied(
                                            self.fg_color.r,
                                            self.fg_color.g,
                                            self.fg_color.b,
                                            80,
                                        ),
                                        Stroke::NONE,
                                    ));
                                }
                                ui.painter().add(egui::Shape::closed_line(
                                    poly,
                                    Stroke::new(1.5, theme::accent()),
                                ));
                            }
                        }
                        ShapeKind::Ellipse => {
                            let cx = (a.x + b.x) * 0.5;
                            let cy = (a.y + b.y) * 0.5;
                            let rx = (b.x - a.x).abs() * 0.5;
                            let ry = (b.y - a.y).abs() * 0.5;
                            let pts: Vec<Pos2> = (0..48)
                                .map(|i| {
                                    let t = i as f32 / 48.0 * std::f32::consts::TAU;
                                    to_screen(Pos2::new(cx + rx * t.cos(), cy + ry * t.sin()))
                                })
                                .collect();
                            ui.painter().add(egui::Shape::closed_line(
                                pts,
                                Stroke::new(1.5, theme::accent()),
                            ));
                        }
                        _ => {}
                    }
                }
                // Live Polygon preview
                if self.shape_kind == ShapeKind::Polygon && !self.shape_points.is_empty() {
                    let mut spts: Vec<Pos2> =
                        self.shape_points.iter().map(|&p| to_screen(p)).collect();
                    if let Some(hp) = response.hover_pos().filter(|p| vp.contains_screen(*p)) {
                        spts.push(hp);
                    }
                    if spts.len() >= 2 {
                        ui.painter().add(egui::Shape::dashed_line(
                            &spts,
                            Stroke::new(1.3, theme::accent()),
                            5.0,
                            3.0,
                        ));
                    }
                    for &pt in &self.shape_points {
                        ui.painter().circle(
                            to_screen(pt),
                            3.8,
                            Color32::WHITE,
                            Stroke::new(1.3, theme::accent()),
                        );
                    }
                }

                // Live Photoshop-style Cubic Bézier Pen path, anchor nodes & tangent handles
                if self.shape_kind == ShapeKind::Bezier && !self.bezier_nodes.is_empty() {
                    let sampled = sample_bezier_path(&self.bezier_nodes, self.bezier_closed);
                    if sampled.len() >= 2 {
                        let screen_curve: Vec<Pos2> = sampled
                            .into_iter()
                            .map(|(x, y)| to_screen(Pos2::new(x, y)))
                            .collect();
                        ui.painter().add(egui::Shape::line(
                            screen_curve,
                            Stroke::new(1.8, theme::accent()),
                        ));
                    }

                    // Rubber-band dashed preview from last node to hovered pointer while path is open
                    let hover_cp = response.hover_pos().filter(|p| vp.contains_screen(*p));
                    let mut closing_hover = false;
                    if !self.bezier_closed
                        && self.bezier_drag.is_none()
                        && let Some(hp) = hover_cp
                        && let Some(last) = self.bezier_nodes.last()
                    {
                        let p0 = to_screen(Pos2::new(last.pos.0, last.pos.1));
                        let out_h = last.out_handle();
                        let s_out = to_screen(Pos2::new(out_h.0, out_h.1));
                        let pts = if (last.out_offset.0.abs() + last.out_offset.1.abs()) > 0.5 {
                            vec![p0, s_out, hp]
                        } else {
                            vec![p0, hp]
                        };
                        ui.painter().add(egui::Shape::dashed_line(
                            &pts,
                            Stroke::new(1.0, Color32::from_rgba_unmultiplied(61, 174, 233, 130)),
                            4.0,
                            4.0,
                        ));
                        if self.bezier_nodes.len() >= 2 {
                            let s0 = to_screen(Pos2::new(
                                self.bezier_nodes[0].pos.0,
                                self.bezier_nodes[0].pos.1,
                            ));
                            if hp.distance(s0) <= 11.0 {
                                closing_hover = true;
                            }
                        }
                    }

                    // Draw tangent handles & square anchor boxes
                    let handle_stroke = Stroke::new(1.0, Color32::from_rgb(175, 210, 235));
                    for (idx, node) in self.bezier_nodes.iter().enumerate() {
                        let sp = to_screen(Pos2::new(node.pos.0, node.pos.1));
                        let has_in = (node.in_offset.0.abs() + node.in_offset.1.abs()) > 0.25;
                        let has_out = (node.out_offset.0.abs() + node.out_offset.1.abs()) > 0.25;
                        if has_in {
                            let hi = to_screen(Pos2::new(node.in_handle().0, node.in_handle().1));
                            ui.painter().line_segment([sp, hi], handle_stroke);
                            ui.painter().circle(
                                hi,
                                3.6,
                                Color32::from_rgb(61, 174, 233),
                                Stroke::new(1.0, Color32::WHITE),
                            );
                        }
                        if has_out {
                            let ho = to_screen(Pos2::new(node.out_handle().0, node.out_handle().1));
                            ui.painter().line_segment([sp, ho], handle_stroke);
                            ui.painter().circle(
                                ho,
                                3.6,
                                Color32::from_rgb(61, 174, 233),
                                Stroke::new(1.0, Color32::WHITE),
                            );
                        }
                        if idx == 0 && closing_hover {
                            ui.painter().circle_stroke(
                                sp,
                                8.0,
                                Stroke::new(1.4, Color32::from_rgb(120, 235, 160)),
                            );
                        }
                        let fill = if idx + 1 == self.bezier_nodes.len() {
                            theme::accent()
                        } else {
                            Color32::WHITE
                        };
                        ui.painter().rect(
                            Rect::from_center_size(sp, Vec2::splat(7.0)),
                            1.0,
                            fill,
                            Stroke::new(1.2, theme::accent()),
                            egui::StrokeKind::Outside,
                        );
                    }
                }

                // Direct on-canvas Text Layer box & blinking caret overlay
                if let Some(lid) = self.editing_text_layer_id
                    && let Some(layer) = self.project.layers.iter().find(|l| l.id == lid)
                    && let Some(td) = &layer.text_data
                {
                    let metrics = measure_text_box(
                        self.fonts.bytes_for(&td.font_name),
                        &td.text,
                        td.font_size,
                    );
                    let x0 = td.origin_x - 4.0;
                    let y0 = td.origin_y - 4.0;
                    let x1 = td.origin_x + metrics.width + 4.0;
                    let y1 = td.origin_y + metrics.height + 4.0;
                    ui.painter().add(egui::Shape::closed_line(
                        vec![
                            to_screen(Pos2::new(x0, y0)),
                            to_screen(Pos2::new(x1, y0)),
                            to_screen(Pos2::new(x1, y1)),
                            to_screen(Pos2::new(x0, y1)),
                        ],
                        Stroke::new(1.1, theme::accent()),
                    ));
                    let blink = (ui.input(|i| i.time) * 2.0) as i64 % 2 == 0;
                    if blink {
                        let caret_top = to_screen(Pos2::new(
                            td.origin_x + metrics.caret_x + 1.0,
                            td.origin_y + metrics.caret_y,
                        ));
                        let caret_bot = to_screen(Pos2::new(
                            td.origin_x + metrics.caret_x + 1.0,
                            td.origin_y + metrics.caret_y + metrics.line_height * 0.9,
                        ));
                        ui.painter().line_segment(
                            [caret_top, caret_bot],
                            Stroke::new(1.8, theme::accent()),
                        );
                    }
                    ui.ctx().request_repaint_after(Duration::from_millis(250));
                }

                // Live Gradient vector preview
                if let Some((a, b)) = self.gradient_drag {
                    let sa = to_screen(a);
                    let sb = to_screen(b);
                    if self.gradient_kind == GradientKind::Radial {
                        ui.painter().circle_stroke(
                            sa,
                            sa.distance(sb).max(1.0),
                            Stroke::new(1.1, Color32::from_rgba_unmultiplied(61, 174, 233, 150)),
                        );
                    }
                    ui.painter().add(egui::Shape::dashed_line(
                        &[sa, sb],
                        Stroke::new(1.4, theme::accent()),
                        6.0,
                        4.0,
                    ));
                    ui.painter().circle(
                        sa,
                        4.0,
                        Color32::from_rgba_unmultiplied(
                            self.fg_color.r,
                            self.fg_color.g,
                            self.fg_color.b,
                            self.fg_color.a.max(120),
                        ),
                        Stroke::new(1.2, Color32::WHITE),
                    );
                    ui.painter()
                        .circle(sb, 4.0, Color32::WHITE, Stroke::new(1.2, theme::accent()));
                }

                if !self.is_playing
                    && matches!(
                        self.tool,
                        ActiveTool::Brush | ActiveTool::Smudge | ActiveTool::Eraser
                    )
                    && let Some(hover_pos) = response.hover_pos()
                    && vp.contains_screen(hover_pos)
                {
                    let cursor_radius = (self.brush.size * 0.5 * scale).max(1.5);
                    ui.painter().circle_stroke(
                        hover_pos,
                        cursor_radius,
                        Stroke::new(1.1, Color32::from_rgba_unmultiplied(40, 44, 52, 190)),
                    );
                }
            });

        if let Some(vp) = text_popover_geom {
            self.render_text_popover(ui.ctx(), vp);
        }
        self.render_canvas_popup(ui.ctx());
    }

    fn handle_canvas_tool_input(
        &mut self,
        ui: &egui::Ui,
        response: &egui::Response,
        vp: ViewportTransform,
    ) {
        if self.is_playing {
            self.finish_active_stroke();
            self.ruler_anchor = None;
            self.ruler_current = None;
            return;
        }

        let scale = vp.scale;
        let to_canvas = |screen_pos: Pos2| -> Pos2 { vp.to_canvas(screen_pos) };
        let to_screen = |cp: Pos2| -> Pos2 { vp.to_screen(cp) };

        let (primary_down, ctrl_held, shift_held, alt_held, picker_held, now, samples, released) =
            ui.input(|i| {
                let down = i.pointer.primary_down();
                let ctrl = i.modifiers.ctrl || i.modifiers.mac_cmd;
                let shift = i.modifiers.shift;
                let alt = i.modifiers.alt;
                let picker = if self.floating_transform.is_some()
                    || (self.tool == ActiveTool::Shape && self.shape_kind == ShapeKind::Bezier)
                {
                    ctrl
                } else {
                    ctrl || alt
                };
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
                (down, ctrl, shift, alt, picker, now, points, released)
            });

        let pressed_inside = response.is_pointer_button_down_on()
            && primary_down
            && response
                .interact_pointer_pos()
                .is_some_and(|p| vp.contains_screen(p));

        // Krita-style Ctrl+Click (or Alt+Click) quick color picker on canvas
        if picker_held
            && (pressed_inside || response.clicked())
            && let Some(pos) = response.interact_pointer_pos()
            && vp.contains_screen(pos)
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

        // Drag editable Symmetry Axis Center handle regardless of active tool
        if self.project.symmetry.mirror_x
            || self.project.symmetry.mirror_y
            || self.project.symmetry.radial_segments > 1
        {
            let wf = self.project.width.max(1) as f32;
            let hf = self.project.height.max(1) as f32;
            let sym_screen = to_screen(Pos2::new(
                wf * self.project.symmetry.center_x,
                hf * self.project.symmetry.center_y,
            ));
            if !self.dragging_symmetry
                && pressed_inside
                && let Some(sp) = response.interact_pointer_pos()
                && sp.distance(sym_screen) <= 11.0
            {
                self.dragging_symmetry = true;
                return;
            }
            if self.dragging_symmetry {
                if let Some((sp, _)) = samples.last().copied() {
                    let cp = to_canvas(sp);
                    let mut nx = (cp.x / wf).clamp(-0.5, 1.5);
                    let mut ny = (cp.y / hf).clamp(-0.5, 1.5);
                    if shift_held {
                        nx = (nx * 4.0).round() / 4.0;
                        ny = (ny * 4.0).round() / 4.0;
                    }
                    self.project.symmetry.center_x = nx;
                    self.project.symmetry.center_y = ny;
                }
                if released || !primary_down {
                    self.dragging_symmetry = false;
                }
                return;
            }
        }

        // Drag perspective vanishing point handles regardless of active tool
        if self.perspective_points_count > 0 {
            let count = usize::from(self.perspective_points_count).min(3);
            if self.dragging_vp.is_none()
                && pressed_inside
                && let Some(sp) = response.interact_pointer_pos()
                && let Some(idx) =
                    (0..count).find(|&i| sp.distance(to_screen(self.perspective_vps[i])) <= 11.0)
            {
                self.dragging_vp = Some(idx);
                return;
            }
            if let Some(idx) = self.dragging_vp {
                if let Some((sp, _)) = samples.last().copied() {
                    self.perspective_vps[idx] = to_canvas(sp);
                }
                if released || !primary_down {
                    self.dragging_vp = None;
                }
                return;
            }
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
                        let edges = [
                            corners[0].lerp(corners[1], 0.5),
                            corners[1].lerp(corners[2], 0.5),
                            corners[2].lerp(corners[3], 0.5),
                            corners[3].lerp(corners[0], 0.5),
                        ];
                        let top_mid = edges[0];
                        let (cx, cy) = xform.center();
                        let center_s = to_screen(Pos2::new(cx, cy));
                        let up_raw = top_mid - center_s;
                        let up_dir = if up_raw.length_sq() > 1e-4 {
                            up_raw.normalized()
                        } else {
                            Vec2::new(0.0, -1.0)
                        };
                        let rot_knob = top_mid + up_dir * 20.0;

                        let mode = if sp.distance(rot_knob) <= 12.0 {
                            TransformDragMode::Rotate
                        } else if let Some((c_idx, _)) = corners
                            .iter()
                            .enumerate()
                            .find(|(_, c)| sp.distance(**c) <= 11.0)
                        {
                            if ctrl_held || self.transform_perspective {
                                TransformDragMode::PerspectiveCorner(c_idx)
                            } else {
                                TransformDragMode::ScaleCorner(c_idx)
                            }
                        } else if !xform.has_perspective()
                            && let Some((e_idx, _)) = edges
                                .iter()
                                .enumerate()
                                .find(|(_, e)| sp.distance(**e) <= 9.0)
                        {
                            TransformDragMode::ScaleEdge(e_idx)
                        } else {
                            TransformDragMode::Move
                        };
                        self.transform_drag = Some((mode, to_canvas(sp)));
                    }

                    if let Some((mode, prev_cp)) = self.transform_drag
                        && let Some((sp, _)) = samples.last().copied()
                    {
                        let cur_cp = to_canvas(sp);
                        let to_local = |p: Pos2, cx: f32, cy: f32, rot: f32| -> Vec2 {
                            let dx = p.x - cx;
                            let dy = p.y - cy;
                            let (sin_a, cos_a) = (-rot).sin_cos();
                            Vec2::new(dx * cos_a - dy * sin_a, dx * sin_a + dy * cos_a)
                        };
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
                            TransformDragMode::PerspectiveCorner(c_idx) => {
                                let delta = cur_cp - prev_cp;
                                xform.corner_offsets[c_idx].0 += delta.x;
                                xform.corner_offsets[c_idx].1 += delta.y;
                            }
                            TransformDragMode::ScaleEdge(e_idx) => {
                                let (cx, cy) = xform.center();
                                let l0 = to_local(prev_cp, cx, cy, xform.rotation_rad);
                                let l1 = to_local(cur_cp, cx, cy, xform.rotation_rad);
                                if e_idx == 1 || e_idx == 3 {
                                    let rx = (l1.x.abs() / l0.x.abs().max(4.0)).clamp(0.5, 2.0);
                                    xform.scale_x = (xform.scale_x * rx).clamp(0.05, 8.0);
                                } else {
                                    let ry = (l1.y.abs() / l0.y.abs().max(4.0)).clamp(0.5, 2.0);
                                    xform.scale_y = (xform.scale_y * ry).clamp(0.05, 8.0);
                                }
                            }
                            TransformDragMode::ScaleCorner(_) => {
                                let (cx, cy) = xform.center();
                                if shift_held {
                                    let d0 = ((prev_cp.x - cx).powi(2) + (prev_cp.y - cy).powi(2))
                                        .sqrt()
                                        .max(4.0);
                                    let d1 = ((cur_cp.x - cx).powi(2) + (cur_cp.y - cy).powi(2))
                                        .sqrt()
                                        .max(4.0);
                                    let ratio = (d1 / d0).clamp(0.5, 2.0);
                                    xform.scale_x = (xform.scale_x * ratio).clamp(0.05, 8.0);
                                    xform.scale_y = (xform.scale_y * ratio).clamp(0.05, 8.0);
                                } else {
                                    let l0 = to_local(prev_cp, cx, cy, xform.rotation_rad);
                                    let l1 = to_local(cur_cp, cx, cy, xform.rotation_rad);
                                    if l0.x.abs() > 4.0 {
                                        let rx = (l1.x.abs() / l0.x.abs()).clamp(0.5, 2.0);
                                        xform.scale_x = (xform.scale_x * rx).clamp(0.05, 8.0);
                                    }
                                    if l0.y.abs() > 4.0 {
                                        let ry = (l1.y.abs() / l0.y.abs()).clamp(0.5, 2.0);
                                        xform.scale_y = (xform.scale_y * ry).clamp(0.05, 8.0);
                                    }
                                }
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
            ActiveTool::MagicWand => {
                if response.clicked()
                    && let Some(pos) = response.interact_pointer_pos()
                    && vp.contains_screen(pos)
                {
                    let cp = to_canvas(pos);
                    let px = (cp.x.floor() as i32).clamp(0, self.project.width as i32 - 1) as u32;
                    let py = (cp.y.floor() as i32).clamp(0, self.project.height as i32 - 1) as u32;
                    let sel = if self.wand_all_layers {
                        self.composite_cache.as_ref().and_then(|buf| {
                            SelectionMask::from_magic_wand(
                                buf,
                                px,
                                py,
                                self.wand_tolerance,
                                self.wand_contiguous,
                            )
                        })
                    } else if let Some(cel) = self.project.active_cel_ref() {
                        SelectionMask::from_magic_wand(
                            cel,
                            px,
                            py,
                            self.wand_tolerance,
                            self.wand_contiguous,
                        )
                    } else {
                        let empty = CanvasBuffer::new(self.project.width, self.project.height);
                        SelectionMask::from_magic_wand(
                            &empty,
                            px,
                            py,
                            self.wand_tolerance,
                            self.wand_contiguous,
                        )
                    };
                    self.set_selection(sel);
                }
            }
            ActiveTool::Brush | ActiveTool::Smudge | ActiveTool::Eraser => {
                if !self.is_drawing && pressed_inside {
                    match self.tool {
                        ActiveTool::Brush => {
                            self.brush.mode = BrushMode::Brush;
                            self.brush.color = self.fg_color;
                        }
                        ActiveTool::Eraser => {
                            self.brush.mode = BrushMode::Eraser;
                        }
                        ActiveTool::Smudge => {
                            self.brush.mode = if self.smudge_blur_mode {
                                BrushMode::Blur
                            } else {
                                BrushMode::Smudge
                            };
                        }
                        _ => {}
                    }
                    let before_buf = self.project.active_cel_ref().cloned().unwrap_or_else(|| {
                        CanvasBuffer::new(self.project.width, self.project.height)
                    });
                    if let Some((layer_id, _)) = self.project.ensure_active_cel_mut() {
                        self.active_stroke = Some(StrokeRecorder::begin(
                            layer_id,
                            self.project.active_frame,
                            &before_buf,
                        ));
                        let initial_force = samples
                            .iter()
                            .find_map(|(_, f)| *f)
                            .or_else(|| self.stylus_monitor.recent_pressure());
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
                    let x11_force = self.stylus_monitor.recent_pressure();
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
                        let hw_force = stylus_force.or(x11_force);
                        if let Some(f) = hw_force {
                            self.last_stylus_force = Some(f);
                        }
                        let effective_force = hw_force.or(self.last_stylus_force);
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
                if let Some(a) = self.ruler_anchor
                    && let Some((pos, _)) = samples.last().copied()
                {
                    let mut cp = to_canvas(pos);
                    if self.perspective_snap && self.perspective_points_count > 0 {
                        let count = usize::from(self.perspective_points_count).min(3);
                        let delta = cp - a;
                        if delta.length_sq() > 1.0 {
                            let mut best_proj = cp;
                            let mut best_align = -1.0f32;
                            let delta_dir = delta.normalized();
                            for vp in &self.perspective_vps[..count] {
                                let ray = *vp - a;
                                if ray.length_sq() > 1.0 {
                                    let dir = ray.normalized();
                                    let align = delta_dir.dot(dir).abs();
                                    if align > best_align {
                                        best_align = align;
                                        best_proj = a + dir * delta.dot(dir);
                                    }
                                }
                            }
                            cp = best_proj;
                        }
                    } else if shift_held {
                        let d = cp - a;
                        if d.length_sq() > 1.0 {
                            let step = std::f32::consts::FRAC_PI_4 * 0.5; // 22.5 deg snap
                            let angle = (d.y.atan2(d.x) / step).round() * step;
                            let len = d.length();
                            cp = a + Vec2::new(angle.cos(), angle.sin()) * len;
                        }
                    }
                    self.ruler_current = Some(cp);
                }
                if (released || !primary_down)
                    && let (Some(a), Some(b)) =
                        (self.ruler_anchor.take(), self.ruler_current.take())
                {
                    let before_buf = self.project.active_cel_ref().cloned().unwrap_or_else(|| {
                        CanvasBuffer::new(self.project.width, self.project.height)
                    });
                    if let Some((layer_id, _)) = self.project.ensure_active_cel_mut() {
                        let mut ruler_brush = self.brush;
                        ruler_brush.mode = BrushMode::Brush;
                        ruler_brush.color = self.fg_color;
                        let mut rec =
                            StrokeRecorder::begin(layer_id, self.project.active_frame, &before_buf);
                        let dirty = self.project.draw_stroke_segment(
                            a.x,
                            a.y,
                            b.x,
                            b.y,
                            &ruler_brush,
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
            ActiveTool::Shape => match self.shape_kind {
                ShapeKind::Rect | ShapeKind::Ellipse => {
                    if self.shape_drag.is_none()
                        && pressed_inside
                        && let Some(pos) = response.interact_pointer_pos()
                    {
                        let cp = to_canvas(pos);
                        self.shape_drag = Some((cp, cp));
                    }
                    if let Some((a, _)) = self.shape_drag
                        && let Some((pos, _)) = samples.last().copied()
                    {
                        let mut b = to_canvas(pos);
                        if shift_held {
                            let dx = b.x - a.x;
                            let dy = b.y - a.y;
                            let side = dx.abs().max(dy.abs());
                            b.x = a.x + side * if dx < 0.0 { -1.0 } else { 1.0 };
                            b.y = a.y + side * if dy < 0.0 { -1.0 } else { 1.0 };
                        }
                        self.shape_drag = Some((a, b));
                    }
                    if (released || !primary_down)
                        && let Some((a, b)) = self.shape_drag.take()
                    {
                        let mut opts = self.shape_opts;
                        opts.stroke_width = self.brush.size.clamp(1.0, 96.0);
                        if let Some(delta) = self.project.draw_shape_active_cel(
                            self.shape_kind,
                            &[(a.x, a.y), (b.x, b.y)],
                            self.fg_color,
                            opts,
                            self.selection.as_ref(),
                        ) {
                            self.record_dirty(Some(delta.rect));
                            self.push_history(delta);
                        }
                    }
                }
                ShapeKind::Polygon => {
                    if response.double_clicked() {
                        self.commit_active_shape();
                    } else if response.clicked()
                        && let Some(pos) = response.interact_pointer_pos()
                        && vp.contains_screen(pos)
                    {
                        self.shape_points.push(to_canvas(pos));
                    }
                }
                ShapeKind::Bezier => {
                    if self.bezier_drag.is_none()
                        && pressed_inside
                        && let Some(pos) = response.interact_pointer_pos()
                    {
                        let hit_handle = self.bezier_nodes.iter().enumerate().find_map(|(k, n)| {
                            let in_h = to_screen(Pos2::new(n.in_handle().0, n.in_handle().1));
                            if (n.in_offset.0.abs() + n.in_offset.1.abs()) > 0.25
                                && pos.distance(in_h) <= 9.0
                            {
                                return Some(BezierDragMode::DragInHandle(k));
                            }
                            let out_h = to_screen(Pos2::new(n.out_handle().0, n.out_handle().1));
                            if (n.out_offset.0.abs() + n.out_offset.1.abs()) > 0.25
                                && pos.distance(out_h) <= 9.0
                            {
                                return Some(BezierDragMode::DragOutHandle(k));
                            }
                            None
                        });

                        if let Some(mut mode) = hit_handle {
                            if alt_held {
                                match mode {
                                    BezierDragMode::DragInHandle(k)
                                    | BezierDragMode::DragOutHandle(k) => {
                                        self.bezier_nodes[k].broken = true;
                                    }
                                    _ => {}
                                }
                            }
                            self.bezier_drag = Some(mode);
                            let _ = &mut mode;
                        } else if let Some((k, _)) =
                            self.bezier_nodes.iter().enumerate().find(|(_, n)| {
                                pos.distance(to_screen(Pos2::new(n.pos.0, n.pos.1))) <= 10.0
                            })
                        {
                            if k == 0 && !self.bezier_closed && self.bezier_nodes.len() >= 2 {
                                self.bezier_closed = true;
                                self.bezier_drag = Some(BezierDragMode::DragInHandle(0));
                            } else if alt_held {
                                self.bezier_nodes[k].in_offset = (0.0, 0.0);
                                self.bezier_nodes[k].out_offset = (0.0, 0.0);
                                self.bezier_nodes[k].broken = true;
                                self.bezier_drag = Some(BezierDragMode::DragOutHandle(k));
                            } else {
                                self.bezier_drag = Some(BezierDragMode::MoveAnchor(k));
                            }
                        } else {
                            let cp = to_canvas(pos);
                            let idx = self.bezier_nodes.len();
                            self.bezier_nodes.push(BezierNode::corner((cp.x, cp.y)));
                            self.bezier_drag = Some(BezierDragMode::NewHandle(idx));
                        }
                    }

                    if let Some(mode) = self.bezier_drag
                        && let Some((sp, _)) = samples.last().copied()
                    {
                        let cp = to_canvas(sp);
                        match mode {
                            BezierDragMode::NewHandle(k) => {
                                if let Some(node) = self.bezier_nodes.get_mut(k) {
                                    let dx = cp.x - node.pos.0;
                                    let dy = cp.y - node.pos.1;
                                    if (dx * dx + dy * dy).sqrt() * scale > 3.0 {
                                        node.out_offset = (dx, dy);
                                        if alt_held {
                                            node.broken = true;
                                        }
                                        if !node.broken {
                                            node.in_offset = (-dx, -dy);
                                        }
                                    }
                                }
                            }
                            BezierDragMode::MoveAnchor(k) => {
                                if let Some(node) = self.bezier_nodes.get_mut(k) {
                                    node.pos = (cp.x, cp.y);
                                }
                            }
                            BezierDragMode::DragOutHandle(k) => {
                                if let Some(node) = self.bezier_nodes.get_mut(k) {
                                    let dx = cp.x - node.pos.0;
                                    let dy = cp.y - node.pos.1;
                                    if (dx * dx + dy * dy).sqrt() * scale > 2.0 {
                                        node.out_offset = (dx, dy);
                                        if alt_held {
                                            node.broken = true;
                                        }
                                        if !node.broken && !alt_held {
                                            node.in_offset = (-dx, -dy);
                                        }
                                    }
                                }
                            }
                            BezierDragMode::DragInHandle(k) => {
                                if let Some(node) = self.bezier_nodes.get_mut(k) {
                                    let dx = cp.x - node.pos.0;
                                    let dy = cp.y - node.pos.1;
                                    if (dx * dx + dy * dy).sqrt() * scale > 2.0 {
                                        node.in_offset = (dx, dy);
                                        if alt_held {
                                            node.broken = true;
                                        }
                                        if !node.broken && !alt_held {
                                            node.out_offset = (-dx, -dy);
                                        }
                                    }
                                }
                            }
                        }
                    }

                    if released || !primary_down {
                        self.bezier_drag = None;
                    }
                }
            },
            ActiveTool::Gradient => {
                if self.gradient_drag.is_none()
                    && pressed_inside
                    && let Some(pos) = response.interact_pointer_pos()
                {
                    let cp = to_canvas(pos);
                    self.gradient_drag = Some((cp, cp));
                }
                if let Some((a, _)) = self.gradient_drag
                    && let Some((pos, _)) = samples.last().copied()
                {
                    let mut b = to_canvas(pos);
                    if shift_held {
                        let d = b - a;
                        if d.length_sq() > 1.0 {
                            let step = std::f32::consts::FRAC_PI_4 * 0.5;
                            let angle = (d.y.atan2(d.x) / step).round() * step;
                            let len = d.length();
                            b = a + Vec2::new(angle.cos(), angle.sin()) * len;
                        }
                    }
                    self.gradient_drag = Some((a, b));
                }
                if (released || !primary_down)
                    && let Some((a, b)) = self.gradient_drag.take()
                    && a.distance(b) >= 1.0
                {
                    let c1 = if self.gradient_transparent {
                        Rgba::new(self.fg_color.r, self.fg_color.g, self.fg_color.b, 0)
                    } else {
                        self.bg_color
                    };
                    if let Some(delta) = self.project.draw_gradient_active_cel(
                        (a.x, a.y),
                        (b.x, b.y),
                        self.fg_color,
                        c1,
                        self.gradient_kind,
                        self.selection.as_ref(),
                    ) {
                        self.record_dirty(Some(delta.rect));
                        self.push_history(delta);
                    }
                }
            }
            ActiveTool::Bucket => {
                if response.clicked()
                    && let Some(pos) = response.interact_pointer_pos()
                    && vp.contains_screen(pos)
                {
                    let cp = to_canvas(pos);
                    let px = (cp.x.floor() as i32).clamp(0, self.project.width as i32 - 1) as u32;
                    let py = (cp.y.floor() as i32).clamp(0, self.project.height as i32 - 1) as u32;
                    let ref_buf = if self.bucket_all_layers {
                        self.composite_cache.clone()
                    } else {
                        None
                    };
                    if let Some(delta) = self.project.flood_fill_active_cel_advanced(
                        px,
                        py,
                        self.fg_color,
                        self.bucket_tolerance,
                        self.bucket_expand,
                        ref_buf.as_ref(),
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
                    && vp.contains_screen(pos)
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
                // Drag currently edited text layer smoothly on canvas
                if let Some(lid) = self.editing_text_layer_id {
                    if self.text_drag_offset.is_none()
                        && response.drag_started()
                        && primary_down
                        && let Some(sp) = response.interact_pointer_pos()
                    {
                        let cp = to_canvas(sp);
                        if let Some(layer) = self.project.layers.iter().find(|l| l.id == lid)
                            && let Some(td) = &layer.text_data
                        {
                            let m = measure_text_box(
                                self.fonts.bytes_for(&td.font_name),
                                &td.text,
                                td.font_size,
                            );
                            let box_r = Rect::from_min_size(
                                Pos2::new(td.origin_x, td.origin_y),
                                Vec2::new(m.width, m.height),
                            )
                            .expand(12.0);
                            if box_r.contains(cp) {
                                self.text_drag_offset =
                                    Some(cp - Pos2::new(td.origin_x, td.origin_y));
                            }
                        }
                    }
                    if let Some(off) = self.text_drag_offset
                        && primary_down
                        && let Some((sp, _)) = samples.last().copied()
                    {
                        let cp = to_canvas(sp);
                        if let Some(layer) = self.project.layers.iter_mut().find(|l| l.id == lid)
                            && let Some(td) = layer.text_data.as_mut()
                        {
                            td.origin_x = cp.x - off.x;
                            td.origin_y = cp.y - off.y;
                            self.refresh_editing_text_cel();
                        }
                    }
                    if released || !primary_down {
                        self.text_drag_offset = None;
                    }
                }

                if response.clicked()
                    && let Some(pos) = response.interact_pointer_pos()
                    && vp.contains_screen(pos)
                {
                    let cp = to_canvas(pos);
                    let mut hit_layer: Option<(usize, u64)> = None;
                    for (idx, layer) in self.project.layers.iter().enumerate().rev() {
                        if !self.project.is_layer_effectively_visible(idx) {
                            continue;
                        }
                        if let Some(td) = &layer.text_data {
                            let m = measure_text_box(
                                self.fonts.bytes_for(&td.font_name),
                                &td.text,
                                td.font_size,
                            );
                            let r = Rect::from_min_size(
                                Pos2::new(td.origin_x, td.origin_y),
                                Vec2::new(m.width, m.height),
                            )
                            .expand(8.0);
                            if r.contains(cp) {
                                hit_layer = Some((idx, layer.id));
                                break;
                            }
                        }
                    }
                    if let Some((idx, lid)) = hit_layer {
                        self.project.active_layer = idx;
                        self.begin_editing_text_layer(lid);
                    } else {
                        self.commit_active_text_edit();
                        let name_prefix = self.t(TextKey::TextDefaultName).to_owned();
                        let td = TextLayerData {
                            text: String::new(),
                            origin_x: cp.x,
                            origin_y: cp.y,
                            font_size: self.text_font_size,
                            color: self.fg_color,
                            font_name: self.text_font_name.clone(),
                        };
                        let font_bytes = self.fonts.bytes_for(&td.font_name).to_vec();
                        let entry = self.project.add_text_layer(&name_prefix, td, &font_bytes);
                        let new_id = self.project.active_layer_ref().map(|l| l.id);
                        self.push_history(entry);
                        self.invalidate_full_canvas();
                        if let Some(nid) = new_id {
                            self.begin_editing_text_layer(nid);
                        }
                    }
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

fn paint_canvas_quad(
    painter: &egui::Painter,
    tex_id: egui::TextureId,
    corners: &[Pos2; 4],
    tint: Color32,
) {
    let mut mesh = egui::Mesh::with_texture(tex_id);
    let uvs = [
        Pos2::new(0.0, 0.0),
        Pos2::new(1.0, 0.0),
        Pos2::new(1.0, 1.0),
        Pos2::new(0.0, 1.0),
    ];
    for i in 0..4 {
        mesh.vertices.push(egui::epaint::Vertex {
            pos: corners[i],
            uv: uvs[i],
            color: tint,
        });
    }
    mesh.indices.extend_from_slice(&[0, 1, 2, 0, 2, 3]);
    painter.add(egui::Shape::mesh(mesh));
}

impl eframe::App for LelesketchApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if self.last_usage_save.elapsed() >= Duration::from_secs(30) {
            self.save_config();
            self.last_usage_save = Instant::now();
        }
        self.autosave
            .maybe_autosave(&self.project, self.has_unsaved_changes);

        if ctx.input(|i| i.viewport().close_requested()) {
            if self.any_tab_unsaved() && !self.allow_close {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                if let Some(dirty_idx) = self.first_dirty_tab() {
                    self.switch_to_tab(dirty_idx);
                }
                self.pending_discard_action = Some(PendingDiscardAction::CloseWindow);
            } else {
                self.autosave.clear_recovery();
                self.save_config();
            }
        }

        self.handle_dropped_files(&ctx);
        if self.audio_previewing && !self.audio_player.is_active() {
            self.audio_previewing = false;
        }
        let gift_blocking = self.gift_modal.open;
        if !gift_blocking
            && self.pending_discard_action.is_none()
            && !self.autosave.recovery_prompt_open
        {
            self.handle_shortcuts(&ctx);
        }
        self.advance_playback(&ctx);
        self.sync_texture(&ctx);

        self.render_top_bar(ui);
        self.render_tab_strip(ui);
        self.render_status_bar(ui);
        self.render_timeline_panel(ui);
        self.render_tool_dock(ui);
        self.render_right_dock(ui);
        self.render_canvas_viewport(ui);
        self.render_settings_window(&ctx);
        self.render_new_project_modal(&ctx);
        self.render_export_modal(&ctx);
        self.render_unsaved_changes_modal(&ctx);
        self.render_recovery_modal(&ctx);
        self.render_filter_modal(&ctx);
        if let Some(picked) = self.ref_image.render_window(
            &ctx,
            &mut self.layout.show_reference_panel,
            self.language,
            &mut self.os_clipboard,
            self.tool == ActiveTool::Eyedropper,
        ) {
            self.set_fg_color(picked);
            if self.tool == ActiveTool::Eraser {
                self.select_tool(ActiveTool::Brush);
            }
        }
        self.render_history_window(&ctx);
        if self.gift_modal.render(&ctx) && !self.welcome_gift_seen {
            self.welcome_gift_seen = true;
            self.save_config();
        }
        self.sync_window_title(&ctx);

        if self.pending_dirty.is_some()
            || self.xform_dirty
            || self.active_filter.as_ref().is_some_and(|f| f.preview_dirty)
        {
            self.sync_texture(&ctx);
        }
    }
}

impl LelesketchApp {
    fn render_filter_modal(&mut self, ctx: &egui::Context) {
        let Some(kind) = self.active_filter.as_ref().map(|f| f.kind) else {
            return;
        };
        let title = match kind {
            FilterKind::Hsl => self.t(TextKey::FilterHsl),
            FilterKind::BrightnessContrast => self.t(TextKey::FilterBrightnessContrast),
            FilterKind::GaussianBlur => self.t(TextKey::FilterGaussianBlur),
            FilterKind::AutoOutline => self.t(TextKey::FilterAutoOutline),
        };
        let mut do_apply = false;
        let mut do_cancel = false;
        let hue_lbl = self.t(TextKey::Hue).to_owned();
        let sat_lbl = self.t(TextKey::Saturation).to_owned();
        let lit_lbl = self.t(TextKey::Lightness).to_owned();
        let bri_lbl = self.t(TextKey::Brightness).to_owned();
        let con_lbl = self.t(TextKey::Contrast).to_owned();
        let rad_lbl = self.t(TextKey::BlurRadius).to_owned();
        let out_w_lbl = self.t(TextKey::OutlineWidth).to_owned();
        let out_c_lbl = self.t(TextKey::OutlineColor).to_owned();
        let out_pix_lbl = self.t(TextKey::OutlinePixelated).to_owned();
        let out_pos_lbl = self.t(TextKey::OutlinePosLabel).to_owned();
        let out_pos_names = [
            (
                OutlinePosition::Outside,
                self.t(TextKey::OutlineOutside).to_owned(),
            ),
            (
                OutlinePosition::Center,
                self.t(TextKey::OutlineCenter).to_owned(),
            ),
            (
                OutlinePosition::Inside,
                self.t(TextKey::OutlineInside).to_owned(),
            ),
        ];
        let apply_lbl = self.t(TextKey::Apply).to_owned();
        let cancel_lbl = self.t(TextKey::Cancel).to_owned();

        egui::Window::new(title)
            .collapsible(false)
            .resizable(false)
            .default_width(300.0)
            .anchor(egui::Align2::RIGHT_TOP, Vec2::new(-240.0, 48.0))
            .show(ctx, |ui| {
                if let Some(modal) = &mut self.active_filter {
                    let mut changed = false;
                    match modal.kind {
                        FilterKind::Hsl => {
                            changed |= ui
                                .add(
                                    egui::Slider::new(&mut modal.hue_deg, -180.0..=180.0)
                                        .text(hue_lbl)
                                        .suffix("°"),
                                )
                                .changed();
                            changed |= ui
                                .add(
                                    egui::Slider::new(&mut modal.saturation, -100.0..=100.0)
                                        .text(sat_lbl),
                                )
                                .changed();
                            changed |= ui
                                .add(
                                    egui::Slider::new(&mut modal.lightness, -100.0..=100.0)
                                        .text(lit_lbl),
                                )
                                .changed();
                        }
                        FilterKind::BrightnessContrast => {
                            changed |= ui
                                .add(
                                    egui::Slider::new(&mut modal.brightness, -100.0..=100.0)
                                        .text(bri_lbl),
                                )
                                .changed();
                            changed |= ui
                                .add(
                                    egui::Slider::new(&mut modal.contrast, -100.0..=100.0)
                                        .text(con_lbl),
                                )
                                .changed();
                        }
                        FilterKind::GaussianBlur => {
                            changed |= ui
                                .add(
                                    egui::Slider::new(&mut modal.blur_radius, 0.5..=24.0)
                                        .text(rad_lbl)
                                        .suffix(" px"),
                                )
                                .changed();
                        }
                        FilterKind::AutoOutline => {
                            changed |= ui
                                .add(
                                    egui::Slider::new(&mut modal.outline_width, 1..=24)
                                        .text(out_w_lbl)
                                        .suffix(" px"),
                                )
                                .changed();
                            let mut col = [
                                modal.outline_color.r,
                                modal.outline_color.g,
                                modal.outline_color.b,
                                modal.outline_color.a,
                            ];
                            ui.horizontal(|ui| {
                                ui.label(&out_c_lbl);
                                if ui.color_edit_button_srgba_unmultiplied(&mut col).changed() {
                                    modal.outline_color = Rgba::new(col[0], col[1], col[2], col[3]);
                                    changed = true;
                                }
                            });
                            ui.horizontal(|ui| {
                                ui.label(&out_pos_lbl);
                                for (pos_val, pos_lbl) in &out_pos_names {
                                    if ui
                                        .selectable_label(
                                            modal.outline_position == *pos_val,
                                            pos_lbl,
                                        )
                                        .clicked()
                                    {
                                        modal.outline_position = *pos_val;
                                        changed = true;
                                    }
                                }
                            });
                            changed |= ui
                                .checkbox(&mut modal.outline_pixelated, &out_pix_lbl)
                                .changed();
                        }
                    }
                    if changed {
                        modal.preview_dirty = true;
                    }
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui.button(&apply_lbl).clicked() {
                            do_apply = true;
                        }
                        if ui.button(&cancel_lbl).clicked() {
                            do_cancel = true;
                        }
                    });
                }
            });

        if do_apply {
            self.apply_active_filter_modal();
        } else if do_cancel {
            self.active_filter = None;
            self.invalidate_full_canvas();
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
