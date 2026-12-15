//! Dark studio visual theme and custom flat controls inspired by Krita and PhotoCraft.

use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Sense, Stroke, Style, Vec2, Visuals};

pub const BG_CANVAS_SURROUND: Color32 = Color32::from_rgb(22, 24, 28);
pub const BG_PANEL_DARK: Color32 = Color32::from_rgb(29, 32, 37);
pub const BG_PANEL: Color32 = Color32::from_rgb(38, 41, 48);
pub const BG_WIDGET: Color32 = Color32::from_rgb(49, 53, 62);
pub const BG_WIDGET_HOVER: Color32 = Color32::from_rgb(60, 65, 76);
pub const BG_WIDGET_ACTIVE: Color32 = Color32::from_rgb(70, 76, 88);
pub const BORDER_SUBTLE: Color32 = Color32::from_rgb(53, 58, 68);
pub const ACCENT_BLUE: Color32 = Color32::from_rgb(61, 174, 233);
pub const ACCENT_FILL: Color32 = Color32::from_rgb(42, 99, 130);
pub const ACCENT_ROW: Color32 = Color32::from_rgb(38, 72, 94);
pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(226, 229, 235);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(154, 161, 174);

/// Applies a cohesive cool-grey dark studio theme with a locked 2px corner radius.
pub fn apply_studio_theme(ctx: &egui::Context) {
    let mut style = Style::default();
    let mut v = Visuals::dark();

    v.panel_fill = BG_PANEL;
    v.window_fill = BG_PANEL;
    v.extreme_bg_color = BG_PANEL_DARK;
    v.faint_bg_color = Color32::from_rgb(43, 47, 55);
    v.override_text_color = Some(TEXT_PRIMARY);
    v.slider_trailing_fill = true;

    let r = CornerRadius::same(2);
    v.window_corner_radius = r;
    v.menu_corner_radius = r;
    v.window_stroke = Stroke::new(1.0, BORDER_SUBTLE);

    v.selection.bg_fill = ACCENT_ROW;
    v.selection.stroke = Stroke::new(1.0, ACCENT_BLUE);

    v.widgets.noninteractive.bg_fill = BG_PANEL;
    v.widgets.noninteractive.weak_bg_fill = BG_PANEL;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER_SUBTLE);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT_MUTED);
    v.widgets.noninteractive.corner_radius = r;

    v.widgets.inactive.bg_fill = BG_WIDGET;
    v.widgets.inactive.weak_bg_fill = BG_WIDGET;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER_SUBTLE);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT_PRIMARY);
    v.widgets.inactive.corner_radius = r;

    v.widgets.hovered.bg_fill = BG_WIDGET_HOVER;
    v.widgets.hovered.weak_bg_fill = BG_WIDGET_HOVER;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, ACCENT_BLUE);
    v.widgets.hovered.fg_stroke = Stroke::new(1.2, Color32::WHITE);
    v.widgets.hovered.corner_radius = r;

    v.widgets.active.bg_fill = BG_WIDGET_ACTIVE;
    v.widgets.active.weak_bg_fill = BG_WIDGET_ACTIVE;
    v.widgets.active.bg_stroke = Stroke::new(1.0, ACCENT_BLUE);
    v.widgets.active.fg_stroke = Stroke::new(1.2, Color32::WHITE);
    v.widgets.active.corner_radius = r;

    style.visuals = v;
    style.spacing.item_spacing = Vec2::new(5.0, 4.0);
    style.spacing.button_padding = Vec2::new(7.0, 3.0);
    style.spacing.indent = 10.0;

    ctx.set_theme(egui::Theme::Dark);
    ctx.set_style_of(egui::Theme::Dark, style);
}

/// Renders a clickable collapsible docker section header bar (`▾` / `▸`) and returns `true` when toggled.
pub fn collapsible_docker_header(ui: &mut egui::Ui, title: &str, collapsed: &mut bool) -> bool {
    let width = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 22.0), Sense::click());
    let bg = if resp.hovered() {
        BG_WIDGET
    } else {
        BG_PANEL_DARK
    };
    ui.painter().rect_filled(rect, 0.0, bg);
    ui.painter().line_segment(
        [
            Pos2::new(rect.left(), rect.bottom()),
            Pos2::new(rect.right(), rect.bottom()),
        ],
        Stroke::new(1.0, BORDER_SUBTLE),
    );
    let arrow = if *collapsed { "▸" } else { "▾" };
    ui.painter().text(
        Pos2::new(rect.left() + 7.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        format!("{arrow}  {title}"),
        egui::FontId::proportional(11.5),
        TEXT_PRIMARY,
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
///
/// Dragging horizontally anywhere along the bar updates `value` smoothly without
/// chunky default slider knobs.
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
    painter.rect_filled(rect, 2.0, BG_PANEL_DARK);

    if frac > 0.0 {
        let fill_rect =
            Rect::from_min_size(rect.min, Vec2::new(rect.width() * frac, rect.height()));
        let fill_color = if response.dragged() || response.hovered() {
            Color32::from_rgb(52, 122, 160)
        } else {
            ACCENT_FILL
        };
        painter.rect_filled(fill_rect, 2.0, fill_color);
    }

    let border_color = if response.dragged() || response.hovered() {
        ACCENT_BLUE
    } else {
        BORDER_SUBTLE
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
        TEXT_PRIMARY,
    );
    painter.text(
        Pos2::new(rect.right() - 7.0, rect.center().y),
        egui::Align2::RIGHT_CENTER,
        value_text,
        egui::FontId::monospace(11.0),
        TEXT_PRIMARY,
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
