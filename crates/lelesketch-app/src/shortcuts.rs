//! Configurable keyboard shortcuts and user preferences persistence.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use eframe::egui::{self, Key};
use lelesketch_core::{BrushSettings, Language, PressureMode, Rgba, TextKey};
use serde::{Deserialize, Serialize};

use crate::theme::ThemeConfig;

/// Every bindable action in `lelesketch`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum AppAction {
    ToolBrush,
    ToolSmudge,
    ToolEraser,
    ToolBucket,
    ToolGradient,
    ToolShape,
    ToolRuler,
    ToolMoveTransform,
    ToolRectSelect,
    ToolLassoSelect,
    ToolMagicWand,
    ToolText,
    ToolEyedropper,
    BrushSizeDown,
    BrushSizeUp,
    SwapColors,
    ToggleMirrorX,
    ToggleMirrorY,
    ToggleOnionSkin,
    FitView,
    ZoomIn,
    ZoomOut,
    Undo,
    Redo,
    Copy,
    Cut,
    Paste,
    SelectAll,
    Deselect,
    InvertSelection,
    DeleteSelection,
    ClearCel,
    FlipHorizontal,
    FlipVertical,
    PlayPause,
    PrevFrame,
    NextFrame,
    AddFrame,
    NewKeyframe,
    DuplicateFrame,
}

impl AppAction {
    pub(crate) const ALL: [Self; 40] = [
        Self::ToolBrush,
        Self::ToolSmudge,
        Self::ToolEraser,
        Self::ToolBucket,
        Self::ToolGradient,
        Self::ToolShape,
        Self::ToolRuler,
        Self::ToolMoveTransform,
        Self::ToolRectSelect,
        Self::ToolLassoSelect,
        Self::ToolMagicWand,
        Self::ToolText,
        Self::ToolEyedropper,
        Self::BrushSizeDown,
        Self::BrushSizeUp,
        Self::SwapColors,
        Self::ToggleMirrorX,
        Self::ToggleMirrorY,
        Self::ToggleOnionSkin,
        Self::FitView,
        Self::ZoomIn,
        Self::ZoomOut,
        Self::Undo,
        Self::Redo,
        Self::Copy,
        Self::Cut,
        Self::Paste,
        Self::SelectAll,
        Self::Deselect,
        Self::InvertSelection,
        Self::DeleteSelection,
        Self::ClearCel,
        Self::FlipHorizontal,
        Self::FlipVertical,
        Self::PlayPause,
        Self::PrevFrame,
        Self::NextFrame,
        Self::AddFrame,
        Self::NewKeyframe,
        Self::DuplicateFrame,
    ];

    #[must_use]
    pub(crate) const fn label_key(self) -> TextKey {
        match self {
            Self::ToolBrush => TextKey::Brush,
            Self::ToolSmudge => TextKey::Smudge,
            Self::ToolEraser => TextKey::Eraser,
            Self::ToolBucket => TextKey::Bucket,
            Self::ToolGradient => TextKey::GradientTool,
            Self::ToolShape => TextKey::ShapeTool,
            Self::ToolRuler => TextKey::Ruler,
            Self::ToolMoveTransform => TextKey::MoveTransform,
            Self::ToolRectSelect => TextKey::RectSelect,
            Self::ToolLassoSelect => TextKey::LassoSelect,
            Self::ToolMagicWand => TextKey::MagicWand,
            Self::ToolText => TextKey::TextTool,
            Self::ToolEyedropper => TextKey::Eyedropper,
            Self::BrushSizeDown => TextKey::BrushSizeDown,
            Self::BrushSizeUp => TextKey::BrushSizeUp,
            Self::SwapColors => TextKey::SwapColors,
            Self::ToggleMirrorX => TextKey::MirrorX,
            Self::ToggleMirrorY => TextKey::MirrorY,
            Self::ToggleOnionSkin => TextKey::OnionSkin,
            Self::FitView => TextKey::ResetView,
            Self::ZoomIn => TextKey::ZoomIn,
            Self::ZoomOut => TextKey::ZoomOut,
            Self::Undo => TextKey::Undo,
            Self::Redo => TextKey::Redo,
            Self::Copy => TextKey::Copy,
            Self::Cut => TextKey::Cut,
            Self::Paste => TextKey::Paste,
            Self::SelectAll => TextKey::SelectAll,
            Self::Deselect => TextKey::Deselect,
            Self::InvertSelection => TextKey::InvertSelection,
            Self::DeleteSelection => TextKey::DeleteSelection,
            Self::ClearCel => TextKey::ClearLayer,
            Self::FlipHorizontal => TextKey::FlipHorizontal,
            Self::FlipVertical => TextKey::FlipVertical,
            Self::PlayPause => TextKey::PlayPause,
            Self::PrevFrame => TextKey::PrevFrame,
            Self::NextFrame => TextKey::NextFrame,
            Self::AddFrame => TextKey::AddFrame,
            Self::NewKeyframe => TextKey::NewKeyframe,
            Self::DuplicateFrame => TextKey::DuplicateFrame,
        }
    }
}

/// Serializable key combination (`Ctrl`/`Shift`/`Alt` + logical `egui::Key` name).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct KeyBinding {
    pub(crate) key: String,
    pub(crate) ctrl: bool,
    pub(crate) shift: bool,
    pub(crate) alt: bool,
}

impl KeyBinding {
    #[must_use]
    pub(crate) fn new(key: Key, ctrl: bool, shift: bool, alt: bool) -> Self {
        Self {
            key: key.name().to_owned(),
            ctrl,
            shift,
            alt,
        }
    }

    #[must_use]
    pub(crate) fn egui_key(&self) -> Option<Key> {
        Key::from_name(&self.key)
    }

    #[must_use]
    pub(crate) fn display(&self) -> String {
        let mut parts = Vec::with_capacity(4);
        if self.ctrl {
            parts.push("Ctrl");
        }
        if self.shift {
            parts.push("Shift");
        }
        if self.alt {
            parts.push("Alt");
        }
        parts.push(&self.key);
        parts.join(" + ")
    }

    #[must_use]
    pub(crate) fn is_pressed(&self, i: &egui::InputState) -> bool {
        let Some(key) = self.egui_key() else {
            return false;
        };
        let cmd = i.modifiers.ctrl || i.modifiers.mac_cmd;
        i.key_pressed(key)
            && self.ctrl == cmd
            && self.shift == i.modifiers.shift
            && self.alt == i.modifiers.alt
    }
}

/// Active keyboard shortcut mapping with Krita-inspired defaults.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct ShortcutMap {
    pub(crate) bindings: BTreeMap<AppAction, Option<KeyBinding>>,
}

impl Default for ShortcutMap {
    fn default() -> Self {
        use Key::*;
        let mut b = BTreeMap::new();
        let mut set = |act: AppAction, key: Key, ctrl: bool, shift: bool, alt: bool| {
            b.insert(act, Some(KeyBinding::new(key, ctrl, shift, alt)));
        };

        set(AppAction::ToolBrush, B, false, false, false);
        set(AppAction::ToolSmudge, N, false, false, false);
        set(AppAction::ToolEraser, E, false, false, false);
        set(AppAction::ToolBucket, F, false, false, false);
        set(AppAction::ToolGradient, G, false, false, false);
        set(AppAction::ToolShape, U, false, false, false);
        set(AppAction::ToolRuler, L, false, false, false);
        set(AppAction::ToolMoveTransform, T, true, false, false);
        set(AppAction::ToolRectSelect, M, false, false, false);
        set(AppAction::ToolLassoSelect, Q, false, false, false);
        set(AppAction::ToolMagicWand, W, false, false, false);
        set(AppAction::ToolText, T, false, false, false);
        set(AppAction::ToolEyedropper, I, false, false, false);

        set(AppAction::BrushSizeDown, OpenBracket, false, false, false);
        set(AppAction::BrushSizeUp, CloseBracket, false, false, false);
        set(AppAction::SwapColors, X, false, false, false);
        set(AppAction::ToggleMirrorX, H, false, false, false);
        set(AppAction::ToggleMirrorY, Y, false, true, false);
        set(AppAction::ToggleOnionSkin, O, false, false, false);
        set(AppAction::FitView, Num0, true, false, false);
        set(AppAction::ZoomIn, Equals, true, false, false);
        set(AppAction::ZoomOut, Minus, true, false, false);

        set(AppAction::Undo, Z, true, false, false);
        set(AppAction::Redo, Z, true, true, false);
        set(AppAction::Copy, C, true, false, false);
        set(AppAction::Cut, X, true, false, false);
        set(AppAction::Paste, V, true, false, false);
        set(AppAction::SelectAll, A, true, false, false);
        set(AppAction::Deselect, A, true, true, false);
        set(AppAction::InvertSelection, I, true, true, false);
        set(AppAction::DeleteSelection, Delete, false, false, false);
        set(AppAction::ClearCel, Backspace, false, false, false);
        set(AppAction::FlipHorizontal, H, true, true, false);
        set(AppAction::FlipVertical, V, true, true, false);

        set(AppAction::PlayPause, Space, false, false, false);
        set(AppAction::PrevFrame, Comma, false, false, false);
        set(AppAction::NextFrame, Period, false, false, false);
        set(AppAction::AddFrame, N, true, false, false);
        set(AppAction::NewKeyframe, K, false, false, false);
        set(AppAction::DuplicateFrame, D, true, false, false);

        Self { bindings: b }
    }
}

impl ShortcutMap {
    /// Returns true if `action` is bound directly to plain `Space`.
    #[must_use]
    pub(crate) fn is_plain_space(&self, action: AppAction) -> bool {
        self.bindings
            .get(&action)
            .and_then(|opt| opt.as_ref())
            .is_some_and(|b| b.egui_key() == Some(Key::Space) && !b.ctrl && !b.shift && !b.alt)
    }

    /// Returns true if any action is bound to `key + (ctrl, shift, alt)`.
    #[must_use]
    pub(crate) fn has_binding(&self, key: Key, ctrl: bool, shift: bool, alt: bool) -> bool {
        self.bindings.values().flatten().any(|b| {
            b.egui_key() == Some(key) && b.ctrl == ctrl && b.shift == shift && b.alt == alt
        })
    }

    /// Returns the display string for an action's shortcut, if bound.
    #[must_use]
    pub(crate) fn label(&self, action: AppAction) -> String {
        self.bindings
            .get(&action)
            .and_then(|opt| opt.as_ref())
            .map_or_else(|| "—".to_owned(), KeyBinding::display)
    }

    /// Assigns `binding` to `action`, clearing any conflicting action with the same key.
    pub(crate) fn rebind(&mut self, action: AppAction, binding: KeyBinding) {
        for (&other_act, slot) in &mut self.bindings {
            if other_act != action && slot.as_ref() == Some(&binding) {
                *slot = None;
            }
        }
        self.bindings.insert(action, Some(binding));
    }

    /// Evaluates which actions match the current frame's keyboard input.
    #[must_use]
    pub(crate) fn triggered(&self, i: &egui::InputState) -> Vec<AppAction> {
        let mut out = Vec::new();
        for &action in &AppAction::ALL {
            if let Some(Some(binding)) = self.bindings.get(&action)
                && binding.is_pressed(i)
            {
                out.push(action);
            }
        }
        out
    }
}

/// Studio workspace panel visibility and resizable dimensions (`config.json`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct LayoutConfig {
    pub(crate) animation_enabled: bool,
    pub(crate) show_tool_dock: bool,
    pub(crate) show_right_dock: bool,
    pub(crate) show_color_panel: bool,
    pub(crate) show_layers_panel: bool,
    pub(crate) show_presets_panel: bool,
    pub(crate) show_status_bar: bool,
    pub(crate) show_reference_panel: bool,
    pub(crate) show_history_panel: bool,
    pub(crate) collapse_color_panel: bool,
    pub(crate) collapse_layers_panel: bool,
    pub(crate) collapse_presets_panel: bool,
    pub(crate) color_wheel_size: f32,
    pub(crate) layers_list_height: f32,
    pub(crate) timeline_height: f32,
    pub(crate) right_dock_width: f32,
    pub(crate) tool_dock_width: f32,
}

impl Default for LayoutConfig {
    fn default() -> Self {
        Self {
            animation_enabled: true,
            show_tool_dock: true,
            show_right_dock: true,
            show_color_panel: true,
            show_layers_panel: true,
            show_presets_panel: true,
            show_status_bar: true,
            show_reference_panel: false,
            show_history_panel: false,
            collapse_color_panel: false,
            collapse_layers_panel: false,
            collapse_presets_panel: false,
            color_wheel_size: 164.0,
            layers_list_height: 112.0,
            timeline_height: 154.0,
            right_dock_width: 274.0,
            tool_dock_width: 46.0,
        }
    }
}

/// Persistent stylus/pen pressure settings (`config.json`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct PenConfig {
    pub(crate) pressure_mode: PressureMode,
    pub(crate) pressure_size: bool,
    pub(crate) pressure_opacity: bool,
    pub(crate) pressure_hardness: bool,
    pub(crate) pressure_min_size: f32,
    pub(crate) pressure_min_opacity: f32,
    pub(crate) pressure_gamma: f32,
    pub(crate) pressure_smoothing: f32,
}

impl Default for PenConfig {
    fn default() -> Self {
        Self::from_brush(&BrushSettings::default())
    }
}

impl PenConfig {
    #[must_use]
    pub(crate) fn from_brush(brush: &BrushSettings) -> Self {
        Self {
            pressure_mode: brush.pressure_mode,
            pressure_size: brush.pressure_size,
            pressure_opacity: brush.pressure_opacity,
            pressure_hardness: brush.pressure_hardness,
            pressure_min_size: brush.pressure_min_size,
            pressure_min_opacity: brush.pressure_min_opacity,
            pressure_gamma: brush.pressure_gamma,
            pressure_smoothing: brush.pressure_smoothing,
        }
    }

    pub(crate) fn apply_to(self, brush: &mut BrushSettings) {
        brush.pressure_mode = self.pressure_mode;
        brush.pressure_size = self.pressure_size;
        brush.pressure_opacity = self.pressure_opacity;
        brush.pressure_hardness = self.pressure_hardness;
        brush.pressure_min_size = self.pressure_min_size.clamp(0.02, 1.0);
        brush.pressure_min_opacity = self.pressure_min_opacity.clamp(0.02, 1.0);
        brush.pressure_gamma = self.pressure_gamma.clamp(0.3, 2.5);
        brush.pressure_smoothing = self.pressure_smoothing.clamp(0.0, 0.85);
    }
}

/// Persistent user configuration (`config.json`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct UserConfig {
    #[serde(default)]
    pub(crate) config_version: u32,
    pub(crate) language: String,
    pub(crate) palette: Vec<[u8; 4]>,
    pub(crate) shortcuts: ShortcutMap,
    #[serde(default)]
    pub(crate) welcome_gift_seen: bool,
    #[serde(default)]
    pub(crate) total_usage_secs: u64,
    #[serde(default)]
    pub(crate) layout: LayoutConfig,
    #[serde(default)]
    pub(crate) pen: PenConfig,
    #[serde(default)]
    pub(crate) theme: ThemeConfig,
}

impl Default for UserConfig {
    fn default() -> Self {
        Self {
            config_version: 2,
            language: "en".to_owned(),
            palette: default_palette()
                .into_iter()
                .map(|c| [c.r, c.g, c.b, c.a])
                .collect(),
            shortcuts: ShortcutMap::default(),
            welcome_gift_seen: false,
            total_usage_secs: 0,
            layout: LayoutConfig::default(),
            pen: PenConfig::default(),
            theme: ThemeConfig::default(),
        }
    }
}

impl UserConfig {
    #[must_use]
    pub(crate) fn load() -> Self {
        let Some(path) = config_path() else {
            return Self::default();
        };
        let Ok(bytes) = fs::read(path) else {
            return Self::default();
        };
        let mut cfg: Self = serde_json::from_slice(&bytes).unwrap_or_default();
        let mut needs_save = false;
        // Ensure newly added actions always exist in loaded shortcut maps.
        let defaults = ShortcutMap::default();
        for &action in &AppAction::ALL {
            cfg.shortcuts
                .bindings
                .entry(action)
                .or_insert_with(|| defaults.bindings.get(&action).cloned().flatten());
        }
        // Upgrade v1 configs where PlayPause defaulted to P so Space controls playback.
        if cfg.config_version < 2 {
            let old_play = KeyBinding::new(Key::P, false, false, false);
            if cfg.shortcuts.bindings.get(&AppAction::PlayPause) == Some(&Some(old_play)) {
                cfg.shortcuts.rebind(
                    AppAction::PlayPause,
                    KeyBinding::new(Key::Space, false, false, false),
                );
            }
            cfg.config_version = 2;
            needs_save = true;
        }
        if cfg.palette.is_empty() {
            cfg.palette = default_palette()
                .into_iter()
                .map(|c| [c.r, c.g, c.b, c.a])
                .collect();
        }
        if needs_save {
            cfg.save();
        }
        cfg
    }

    pub(crate) fn save(&self) {
        let Some(path) = config_path() else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = fs::write(path, json);
        }
    }

    #[must_use]
    pub(crate) fn parsed_language(&self) -> Language {
        if self.language == "pt-BR" {
            Language::PtBr
        } else {
            Language::En
        }
    }

    #[must_use]
    pub(crate) fn parsed_palette(&self) -> Vec<Rgba> {
        self.palette
            .iter()
            .map(|&[r, g, b, a]| Rgba::new(r, g, b, a))
            .collect()
    }
}

#[must_use]
pub(crate) fn default_palette() -> Vec<Rgba> {
    vec![
        Rgba::new(24, 24, 28, 255),
        Rgba::new(255, 255, 255, 255),
        Rgba::new(140, 146, 158, 255),
        Rgba::new(225, 68, 76, 255),
        Rgba::new(242, 140, 56, 255),
        Rgba::new(242, 198, 60, 255),
        Rgba::new(72, 186, 114, 255),
        Rgba::new(61, 174, 233, 255),
        Rgba::new(98, 114, 224, 255),
        Rgba::new(168, 96, 224, 255),
    ]
}

pub(crate) fn app_data_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    if let Ok(appdata) = std::env::var("APPDATA") {
        return Some(PathBuf::from(appdata).join("lelesketch"));
    }
    if let Ok(home) = std::env::var("HOME") {
        return Some(PathBuf::from(home).join(".config").join("lelesketch"));
    }
    None
}

fn config_path() -> Option<PathBuf> {
    app_data_dir().map(|dir| dir.join("config.json"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn user_config_roundtrips_layout_and_pen_settings() {
        let mut cfg = UserConfig::default();
        cfg.layout.animation_enabled = false;
        cfg.layout.show_presets_panel = false;
        cfg.layout.layers_list_height = 220.0;
        cfg.layout.timeline_height = 240.0;
        cfg.layout.right_dock_width = 320.0;
        cfg.layout.tool_dock_width = 58.0;
        cfg.pen.pressure_gamma = 1.4;
        cfg.pen.pressure_hardness = true;
        cfg.theme.base = crate::theme::BaseTheme::NightRose;
        cfg.theme.accent_rgb = [225, 118, 156];

        let json = serde_json::to_string(&cfg).unwrap();
        let parsed: UserConfig = serde_json::from_str(&json).unwrap();
        assert!(!parsed.layout.animation_enabled);
        assert!(!parsed.layout.show_presets_panel);
        assert!((parsed.layout.layers_list_height - 220.0).abs() < 0.01);
        assert!((parsed.layout.timeline_height - 240.0).abs() < 0.01);
        assert!((parsed.layout.right_dock_width - 320.0).abs() < 0.01);
        assert!((parsed.layout.tool_dock_width - 58.0).abs() < 0.01);
        assert!((parsed.pen.pressure_gamma - 1.4).abs() < 0.01);
        assert!(parsed.pen.pressure_hardness);
        assert_eq!(parsed.theme.base, crate::theme::BaseTheme::NightRose);
        assert_eq!(parsed.theme.accent_rgb, [225, 118, 156]);
    }
}
