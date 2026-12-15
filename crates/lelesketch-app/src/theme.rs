//! Dynamic studio theme engine with base theme presets and customizable accent color.

use std::sync::atomic::{AtomicU32, Ordering};

use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Sense, Stroke, Style, Vec2, Visuals};
use lelesketch_core::TextKey;
use serde::{Deserialize, Serialize};

/// Available base UI surface palettes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum BaseTheme {
    #[default]
    DarkSlate,
    OledBlack,
    NightRose,
    WarmMocha,
    LightStudio,
}

impl BaseTheme {
    pub const ALL: [Self; 5] = [
        Self::DarkSlate,
        Self::OledBlack,
        Self::NightRose,
        Self::WarmMocha,
        Self::LightStudio,
    ];

    #[must_use]
    pub const fn label_key(self) -> TextKey {
        match self {
            Self::DarkSlate => TextKey::ThemeDarkSlate,
            Self::OledBlack => TextKey::ThemeOledBlack,
            Self::NightRose => TextKey::ThemeNightRose,
            Self::WarmMocha => TextKey::ThemeWarmMocha,
            Self::LightStudio => TextKey::ThemeLightStudio,
        }
    }

    #[must_use]
    pub const fn default_accent(self) -> [u8; 3] {
        match self {
            Self::DarkSlate => [61, 174, 233],
            Self::OledBlack => [88, 166, 255],
            Self::NightRose => [225, 118, 156],
            Self::WarmMocha => [224, 156, 86],
            Self::LightStudio => [38, 132, 214],
        }
    }
}

/// Persistent user appearance settings (`config.json`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ThemeConfig {
    pub base: BaseTheme,
    pub accent_rgb: [u8; 3],
}

impl Default for ThemeConfig {
    fn default() -> Self {
        Self {
            base: BaseTheme::DarkSlate,
            accent_rgb: BaseTheme::DarkSlate.default_accent(),
        }
    }
}

/// Resolved runtime UI color palette derived from [`ThemeConfig`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThemePalette {
    pub is_light: bool,
    pub bg_canvas_surround: Color32,
    pub bg_panel_dark: Color32,
    pub bg_panel: Color32,
    pub bg_widget: Color32,
    pub bg_widget_hover: Color32,
    pub bg_widget_active: Color32,
    pub border_subtle: Color32,
    pub accent: Color32,
    pub accent_fill: Color32,
    pub accent_fill_hover: Color32,
    pub accent_row: Color32,
    pub text_primary: Color32,
    pub text_muted: Color32,
    pub text_on_accent: Color32,
}

impl ThemePalette {
    #[must_use]
    pub fn from_config(cfg: &ThemeConfig) -> Self {
        let (
            is_light,
            bg_canvas_surround,
            bg_panel_dark,
            bg_panel,
            bg_widget,
            bg_widget_hover,
            bg_widget_active,
            border_subtle,
            text_primary,
            text_muted,
        ) = match cfg.base {
            BaseTheme::DarkSlate => (
                false,
                Color32::from_rgb(22, 24, 28),
                Color32::from_rgb(29, 32, 37),
                Color32::from_rgb(38, 41, 48),
                Color32::from_rgb(49, 53, 62),
                Color32::from_rgb(60, 65, 76),
                Color32::from_rgb(70, 76, 88),
                Color32::from_rgb(53, 58, 68),
                Color32::from_rgb(226, 229, 235),
                Color32::from_rgb(154, 161, 174),
            ),
            BaseTheme::OledBlack => (
                false,
                Color32::from_rgb(4, 4, 6),
                Color32::from_rgb(10, 11, 14),
                Color32::from_rgb(17, 19, 23),
                Color32::from_rgb(28, 31, 38),
                Color32::from_rgb(39, 43, 52),
                Color32::from_rgb(50, 56, 68),
                Color32::from_rgb(36, 40, 48),
                Color32::from_rgb(232, 236, 242),
                Color32::from_rgb(144, 152, 166),
            ),
            BaseTheme::NightRose => (
                false,
                Color32::from_rgb(22, 18, 24),
                Color32::from_rgb(30, 24, 33),
                Color32::from_rgb(40, 32, 43),
                Color32::from_rgb(54, 43, 58),
                Color32::from_rgb(68, 54, 73),
                Color32::from_rgb(80, 64, 86),
                Color32::from_rgb(64, 51, 69),
                Color32::from_rgb(238, 228, 236),
                Color32::from_rgb(172, 152, 168),
            ),
            BaseTheme::WarmMocha => (
                false,
                Color32::from_rgb(24, 21, 19),
                Color32::from_rgb(33, 28, 25),
                Color32::from_rgb(44, 38, 34),
                Color32::from_rgb(57, 49, 44),
                Color32::from_rgb(70, 60, 54),
                Color32::from_rgb(82, 71, 64),
                Color32::from_rgb(66, 57, 51),
                Color32::from_rgb(237, 230, 222),
                Color32::from_rgb(174, 162, 150),
            ),
            BaseTheme::LightStudio => (
                true,
                Color32::from_rgb(206, 211, 219),
                Color32::from_rgb(224, 228, 235),
                Color32::from_rgb(240, 243, 248),
                Color32::from_rgb(227, 231, 238),
                Color32::from_rgb(214, 220, 230),
                Color32::from_rgb(200, 208, 220),
                Color32::from_rgb(186, 194, 206),
                Color32::from_rgb(28, 32, 40),
                Color32::from_rgb(94, 102, 118),
            ),
        };

        let [r, g, b] = cfg.accent_rgb;
        let accent = Color32::from_rgb(r, g, b);
        let accent_fill = if is_light {
            lerp_color(bg_panel_dark, accent, 0.38)
        } else {
            lerp_color(bg_panel_dark, accent, 0.42)
        };
        let accent_fill_hover = if is_light {
            lerp_color(bg_panel_dark, accent, 0.54)
        } else {
            lerp_color(bg_panel_dark, accent, 0.58)
        };
        let accent_row = if is_light {
            lerp_color(bg_panel, accent, 0.24)
        } else {
            lerp_color(bg_panel_dark, accent, 0.28)
        };
        let luma = 0.299 * f32::from(r) + 0.587 * f32::from(g) + 0.114 * f32::from(b);
        let text_on_accent = if luma > 160.0 {
            Color32::from_rgb(20, 22, 28)
        } else {
            Color32::WHITE
        };

        Self {
            is_light,
            bg_canvas_surround,
            bg_panel_dark,
            bg_panel,
            bg_widget,
            bg_widget_hover,
            bg_widget_active,
            border_subtle,
            accent,
            accent_fill,
            accent_fill_hover,
            accent_row,
            text_primary,
            text_muted,
            text_on_accent,
        }
    }
}

#[inline]
fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let blend = |x: u8, y: u8| -> u8 {
        (f32::from(x) + (f32::from(y) - f32::from(x)) * t)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    Color32::from_rgb(
        blend(a.r(), b.r()),
        blend(a.g(), b.g()),
        blend(a.b(), b.b()),
    )
}

#[inline]
const fn pack_c32(c: Color32) -> u32 {
    let [r, g, b, a] = c.to_array();
    u32::from_le_bytes([r, g, b, a])
}

#[inline]
fn unpack_c32(v: u32) -> Color32 {
    let [r, g, b, a] = v.to_le_bytes();
    Color32::from_rgba_premultiplied(r, g, b, a)
}

static S_BG_CANVAS_SURROUND: AtomicU32 = AtomicU32::new(pack_c32(Color32::from_rgb(22, 24, 28)));
static S_BG_PANEL_DARK: AtomicU32 = AtomicU32::new(pack_c32(Color32::from_rgb(29, 32, 37)));
static S_BG_PANEL: AtomicU32 = AtomicU32::new(pack_c32(Color32::from_rgb(38, 41, 48)));
static S_BG_WIDGET: AtomicU32 = AtomicU32::new(pack_c32(Color32::from_rgb(49, 53, 62)));
static S_BG_WIDGET_HOVER: AtomicU32 = AtomicU32::new(pack_c32(Color32::from_rgb(60, 65, 76)));
static S_BORDER_SUBTLE: AtomicU32 = AtomicU32::new(pack_c32(Color32::from_rgb(53, 58, 68)));
static S_ACCENT: AtomicU32 = AtomicU32::new(pack_c32(Color32::from_rgb(61, 174, 233)));
static S_ACCENT_FILL: AtomicU32 = AtomicU32::new(pack_c32(Color32::from_rgb(42, 99, 130)));
static S_ACCENT_FILL_HOVER: AtomicU32 = AtomicU32::new(pack_c32(Color32::from_rgb(52, 122, 160)));
static S_ACCENT_ROW: AtomicU32 = AtomicU32::new(pack_c32(Color32::from_rgb(38, 72, 94)));
static S_TEXT_PRIMARY: AtomicU32 = AtomicU32::new(pack_c32(Color32::from_rgb(226, 229, 235)));
static S_TEXT_MUTED: AtomicU32 = AtomicU32::new(pack_c32(Color32::from_rgb(154, 161, 174)));
static S_TEXT_ON_ACCENT: AtomicU32 = AtomicU32::new(pack_c32(Color32::WHITE));

#[inline]
#[must_use]
pub fn bg_canvas_surround() -> Color32 {
    unpack_c32(S_BG_CANVAS_SURROUND.load(Ordering::Relaxed))
}
#[inline]
#[must_use]
pub fn bg_panel_dark() -> Color32 {
    unpack_c32(S_BG_PANEL_DARK.load(Ordering::Relaxed))
}
#[inline]
#[must_use]
pub fn bg_panel() -> Color32 {
    unpack_c32(S_BG_PANEL.load(Ordering::Relaxed))
}
#[inline]
#[must_use]
pub fn bg_widget() -> Color32 {
    unpack_c32(S_BG_WIDGET.load(Ordering::Relaxed))
}
#[inline]
#[must_use]
pub fn bg_widget_hover() -> Color32 {
    unpack_c32(S_BG_WIDGET_HOVER.load(Ordering::Relaxed))
}
#[inline]
#[must_use]
pub fn border_subtle() -> Color32 {
    unpack_c32(S_BORDER_SUBTLE.load(Ordering::Relaxed))
}
#[inline]
#[must_use]
pub fn accent() -> Color32 {
    unpack_c32(S_ACCENT.load(Ordering::Relaxed))
}
#[inline]
#[must_use]
pub fn accent_fill() -> Color32 {
    unpack_c32(S_ACCENT_FILL.load(Ordering::Relaxed))
}
#[inline]
#[must_use]
pub fn accent_fill_hover() -> Color32 {
    unpack_c32(S_ACCENT_FILL_HOVER.load(Ordering::Relaxed))
}
#[inline]
#[must_use]
pub fn accent_row() -> Color32 {
    unpack_c32(S_ACCENT_ROW.load(Ordering::Relaxed))
}
#[inline]
#[must_use]
pub fn text_primary() -> Color32 {
    unpack_c32(S_TEXT_PRIMARY.load(Ordering::Relaxed))
}
#[inline]
#[must_use]
pub fn text_muted() -> Color32 {
    unpack_c32(S_TEXT_MUTED.load(Ordering::Relaxed))
}
#[inline]
#[must_use]
pub fn text_on_accent() -> Color32 {
    unpack_c32(S_TEXT_ON_ACCENT.load(Ordering::Relaxed))
}

/// Applies `cfg` to the global runtime palette and `egui::Context` visuals immediately.
pub fn apply_studio_theme(ctx: &egui::Context, cfg: &ThemeConfig) {
    let p = ThemePalette::from_config(cfg);
    S_BG_CANVAS_SURROUND.store(pack_c32(p.bg_canvas_surround), Ordering::Relaxed);
    S_BG_PANEL_DARK.store(pack_c32(p.bg_panel_dark), Ordering::Relaxed);
    S_BG_PANEL.store(pack_c32(p.bg_panel), Ordering::Relaxed);
    S_BG_WIDGET.store(pack_c32(p.bg_widget), Ordering::Relaxed);
    S_BG_WIDGET_HOVER.store(pack_c32(p.bg_widget_hover), Ordering::Relaxed);
    S_BORDER_SUBTLE.store(pack_c32(p.border_subtle), Ordering::Relaxed);
    S_ACCENT.store(pack_c32(p.accent), Ordering::Relaxed);
    S_ACCENT_FILL.store(pack_c32(p.accent_fill), Ordering::Relaxed);
    S_ACCENT_FILL_HOVER.store(pack_c32(p.accent_fill_hover), Ordering::Relaxed);
    S_ACCENT_ROW.store(pack_c32(p.accent_row), Ordering::Relaxed);
    S_TEXT_PRIMARY.store(pack_c32(p.text_primary), Ordering::Relaxed);
    S_TEXT_MUTED.store(pack_c32(p.text_muted), Ordering::Relaxed);
    S_TEXT_ON_ACCENT.store(pack_c32(p.text_on_accent), Ordering::Relaxed);

    let mut style = Style::default();
    let mut v = if p.is_light {
        Visuals::light()
    } else {
        Visuals::dark()
    };

    v.panel_fill = p.bg_panel;
    v.window_fill = p.bg_panel;
    v.extreme_bg_color = p.bg_panel_dark;
    v.faint_bg_color = lerp_color(p.bg_panel, p.bg_widget, 0.45);
    v.override_text_color = Some(p.text_primary);
    v.slider_trailing_fill = true;

    let r = CornerRadius::same(2);
    v.window_corner_radius = r;
    v.menu_corner_radius = r;
    v.window_stroke = Stroke::new(1.0, p.border_subtle);

    v.selection.bg_fill = p.accent_row;
    v.selection.stroke = Stroke::new(1.0, p.accent);

    v.widgets.noninteractive.bg_fill = p.bg_panel;
    v.widgets.noninteractive.weak_bg_fill = p.bg_panel;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.border_subtle);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, p.text_muted);
    v.widgets.noninteractive.corner_radius = r;

    v.widgets.inactive.bg_fill = p.bg_widget;
    v.widgets.inactive.weak_bg_fill = p.bg_widget;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, p.border_subtle);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0, p.text_primary);
    v.widgets.inactive.corner_radius = r;

    v.widgets.hovered.bg_fill = p.bg_widget_hover;
    v.widgets.hovered.weak_bg_fill = p.bg_widget_hover;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, p.accent);
    v.widgets.hovered.fg_stroke = Stroke::new(1.2, p.text_primary);
    v.widgets.hovered.corner_radius = r;

    v.widgets.active.bg_fill = p.bg_widget_active;
    v.widgets.active.weak_bg_fill = p.bg_widget_active;
    v.widgets.active.bg_stroke = Stroke::new(1.0, p.accent);
    v.widgets.active.fg_stroke = Stroke::new(1.2, p.text_primary);
    v.widgets.active.corner_radius = r;

    style.visuals = v;
    style.spacing.item_spacing = Vec2::new(5.0, 4.0);
    style.spacing.button_padding = Vec2::new(7.0, 3.0);
    style.spacing.indent = 10.0;

    let target_theme = if p.is_light {
        egui::Theme::Light
    } else {
        egui::Theme::Dark
    };
    ctx.set_theme(target_theme);
    ctx.set_style_of(target_theme, style);
}

/// Renders a clickable collapsible docker section header bar (`▾` / `▸`) and returns `true` when toggled.
pub fn collapsible_docker_header(ui: &mut egui::Ui, title: &str, collapsed: &mut bool) -> bool {
    let width = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 22.0), Sense::click());
    let bg = if resp.hovered() {
        bg_widget()
    } else {
        bg_panel_dark()
    };
    ui.painter().rect_filled(rect, 0.0, bg);
    ui.painter().line_segment(
        [
            Pos2::new(rect.left(), rect.bottom()),
            Pos2::new(rect.right(), rect.bottom()),
        ],
        Stroke::new(1.0, border_subtle()),
    );
    let arrow = if *collapsed { "▸" } else { "▾" };
    ui.painter().text(
        Pos2::new(rect.left() + 7.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        format!("{arrow}  {title}"),
        egui::FontId::proportional(11.5),
        text_primary(),
    );
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if resp.clicked() {
        *collapsed = !*collapsed;
        true
    } else {
        false
    }
}

/// Renders a Krita-style flat horizontal progress scrub bar (`Label` left, `Value` right).
pub fn scrub_bar(
    ui: &mut egui::Ui,
    size: Vec2,
    label: &str,
    value_text: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
) -> bool {
    let (min, max) = (*range.start(), *range.end());
    let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let span = (max - min).max(f32::EPSILON);
    let mut changed = false;

    if (response.dragged() || response.clicked())
        && let Some(pos) = response.interact_pointer_pos()
    {
        let t = ((pos.x - rect.left()) / rect.width().max(1.0)).clamp(0.0, 1.0);
        *value = min + t * span;
        changed = true;
    }

    if response.hovered() {
        let scroll = ui.input(|i| i.smooth_scroll_delta.y);
        if scroll.abs() > 0.1 {
            let step = span * 0.02 * scroll.signum();
            *value = (*value + step).clamp(min, max);
            changed = true;
        }
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
    }

    let frac = ((*value - min) / span).clamp(0.0, 1.0);
    let painter = ui.painter();
    painter.rect_filled(rect, 2.0, bg_panel_dark());

    if frac > 0.0 {
        let fill_rect =
            Rect::from_min_size(rect.min, Vec2::new(rect.width() * frac, rect.height()));
        let fill_color = if response.dragged() || response.hovered() {
            accent_fill_hover()
        } else {
            accent_fill()
        };
        painter.rect_filled(fill_rect, 2.0, fill_color);
    }

    let border_color = if response.dragged() || response.hovered() {
        accent()
    } else {
        border_subtle()
    };
    painter.rect_stroke(
        rect,
        2.0,
        Stroke::new(1.0, border_color),
        egui::StrokeKind::Inside,
    );

    painter.text(
        Pos2::new(rect.left() + 7.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(11.5),
        text_primary(),
    );
    painter.text(
        Pos2::new(rect.right() - 7.0, rect.center().y),
        egui::Align2::RIGHT_CENTER,
        value_text,
        egui::FontId::monospace(11.0),
        text_primary(),
    );

    changed
}

/// Renders a compact Krita-style integer stepper/scrubber bar (`Label  12`).
pub fn int_scrub_bar(
    ui: &mut egui::Ui,
    size: Vec2,
    label: &str,
    value_text: &str,
    value: &mut u32,
    range: std::ops::RangeInclusive<u32>,
) -> bool {
    let (min, max) = (*range.start(), *range.end());
    let mut fval = *value as f32;
    let changed = scrub_bar(
        ui,
        size,
        label,
        value_text,
        &mut fval,
        (min as f32)..=(max as f32),
    );
    if changed {
        let rounded = (fval.round() as u32).clamp(min, max);
        if rounded != *value {
            *value = rounded;
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_palette_derives_contrasting_light_and_dark_colors() {
        let dark = ThemePalette::from_config(&ThemeConfig {
            base: BaseTheme::DarkSlate,
            accent_rgb: [225, 118, 156],
        });
        assert!(!dark.is_light);
        assert_eq!(dark.accent, Color32::from_rgb(225, 118, 156));

        let light = ThemePalette::from_config(&ThemeConfig {
            base: BaseTheme::LightStudio,
            accent_rgb: [250, 240, 120],
        });
        assert!(light.is_light);
        assert!(light.text_primary.r() < 60);
        // Bright accent automatically picks dark text for legibility
        assert!(light.text_on_accent.r() < 60);
    }
}
