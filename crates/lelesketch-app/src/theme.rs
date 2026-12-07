//! Dark studio visual theme inspired by Krita and PhotoCraft.

use eframe::egui::{self, Color32, CornerRadius, Stroke, Style, Visuals};

pub const BG_CANVAS_SURROUND: Color32 = Color32::from_rgb(24, 26, 30);
pub const BG_PANEL: Color32 = Color32::from_rgb(38, 41, 47);
pub const BG_PANEL_DARK: Color32 = Color32::from_rgb(30, 32, 37);
pub const BG_WIDGET: Color32 = Color32::from_rgb(50, 54, 62);
pub const BG_WIDGET_HOVER: Color32 = Color32::from_rgb(63, 68, 78);
pub const BG_WIDGET_ACTIVE: Color32 = Color32::from_rgb(72, 78, 90);
pub const BORDER_SUBTLE: Color32 = Color32::from_rgb(58, 63, 72);
pub const ACCENT_BLUE: Color32 = Color32::from_rgb(61, 174, 233);
pub const ACCENT_BLUE_DIM: Color32 = Color32::from_rgb(43, 118, 160);
pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(228, 231, 236);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(154, 160, 172);

/// Applies the dark creative-studio theme to the `egui::Context`.
pub fn apply_studio_theme(ctx: &egui::Context) {
    let mut style = Style::default();
    let mut v = Visuals::dark();

    v.panel_fill = BG_PANEL;
    v.window_fill = BG_PANEL;
    v.extreme_bg_color = BG_PANEL_DARK;
    v.faint_bg_color = Color32::from_rgb(44, 47, 54);
    v.override_text_color = Some(TEXT_PRIMARY);
    v.slider_trailing_fill = true;

    v.window_corner_radius = CornerRadius::same(4);
    v.menu_corner_radius = CornerRadius::same(4);
    v.window_stroke = Stroke::new(1.0, BORDER_SUBTLE);

    v.selection.bg_fill = ACCENT_BLUE_DIM;
    v.selection.stroke = Stroke::new(1.0, ACCENT_BLUE);

    let r = CornerRadius::same(3);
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
    v.widgets.hovered.fg_stroke = Stroke::new(1.5, Color32::WHITE);
    v.widgets.hovered.corner_radius = r;

    v.widgets.active.bg_fill = BG_WIDGET_ACTIVE;
    v.widgets.active.weak_bg_fill = BG_WIDGET_ACTIVE;
    v.widgets.active.bg_stroke = Stroke::new(1.0, ACCENT_BLUE);
    v.widgets.active.fg_stroke = Stroke::new(1.5, Color32::WHITE);
    v.widgets.active.corner_radius = r;

    style.visuals = v;
    style.spacing.item_spacing = egui::vec2(6.0, 5.0);
    style.spacing.button_padding = egui::vec2(7.0, 4.0);
    style.spacing.indent = 12.0;

    ctx.set_theme(egui::Theme::Dark);
    ctx.set_style_of(egui::Theme::Dark, style);
}

/// Renders a dark docker section header bar like Krita/PhotoCraft panels.
pub fn docker_header(ui: &mut egui::Ui, title: &str) {
    let rect = ui.available_rect_before_wrap();
    let header_rect = egui::Rect::from_min_size(rect.min, egui::vec2(rect.width(), 22.0));
    ui.painter().rect_filled(header_rect, 2.0, BG_PANEL_DARK);
    ui.painter().text(
        egui::pos2(header_rect.min.x + 8.0, header_rect.center().y),
        egui::Align2::LEFT_CENTER,
        title,
        egui::FontId::proportional(11.5),
        TEXT_PRIMARY,
    );
    ui.allocate_space(egui::vec2(rect.width(), 24.0));
}
