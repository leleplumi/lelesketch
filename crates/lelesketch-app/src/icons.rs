//! Crisp vector painter icons for tools, layers, and timeline controls.

use eframe::egui::{self, Color32, Pos2, Rect, Stroke, Vec2};

use crate::theme::{
    ACCENT_BLUE, ACCENT_BLUE_DIM, BG_WIDGET, BG_WIDGET_HOVER, BORDER_SUBTLE, TEXT_PRIMARY,
};

/// Available vector icon glyphs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconKind {
    Brush,
    Eraser,
    Bucket,
    Ruler,
    Eyedropper,
    FitView,
    Undo,
    Redo,
    Plus,
    Duplicate,
    Trash,
    ArrowUp,
    ArrowDown,
    EyeOpen,
    EyeClosed,
    Play,
    Pause,
    PrevFrame,
    NextFrame,
    OnionSkin,
}

/// Draws a compact square icon button with hover/selected chrome.
pub fn icon_button(
    ui: &mut egui::Ui,
    icon: IconKind,
    size: f32,
    selected: bool,
    enabled: bool,
    tooltip: &str,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::click());
    let bg = if !enabled {
        Color32::from_rgb(35, 38, 44)
    } else if selected {
        ACCENT_BLUE_DIM
    } else if response.hovered() {
        BG_WIDGET_HOVER
    } else {
        BG_WIDGET
    };
    let border = if selected && enabled {
        Stroke::new(1.2, ACCENT_BLUE)
    } else {
        Stroke::new(1.0, BORDER_SUBTLE)
    };
    let fg = if !enabled {
        Color32::from_rgb(100, 105, 115)
    } else if selected {
        Color32::WHITE
    } else {
        TEXT_PRIMARY
    };

    ui.painter()
        .rect(rect, 3.0, bg, border, egui::StrokeKind::Inside);
    paint_icon(ui.painter(), rect.shrink(size * 0.22), icon, fg);
    response.on_hover_text(tooltip)
}

/// Draws a lightweight icon without button chrome (used inside layer rows).
pub fn paint_icon(painter: &egui::Painter, rect: Rect, icon: IconKind, color: Color32) {
    let c = rect.center();
    let w = rect.width();
    let h = rect.height();
    let stroke = Stroke::new(1.6, color);

    match icon {
        IconKind::Brush => {
            let tip = Pos2::new(rect.left() + w * 0.15, rect.bottom() - h * 0.15);
            let mid = Pos2::new(rect.left() + w * 0.42, rect.bottom() - h * 0.42);
            let top = Pos2::new(rect.right() - w * 0.12, rect.top() + h * 0.12);
            painter.line_segment([mid, top], Stroke::new(2.3, color));
            painter.circle_filled(tip + Vec2::new(w * 0.1, -h * 0.1), w * 0.14, color);
        }
        IconKind::Eraser => {
            let r = Rect::from_center_size(c, Vec2::new(w * 0.72, h * 0.52));
            painter.rect_stroke(r, 2.0, stroke, egui::StrokeKind::Middle);
            painter.line_segment(
                [
                    Pos2::new(c.x - w * 0.05, r.top()),
                    Pos2::new(c.x - w * 0.05, r.bottom()),
                ],
                stroke,
            );
        }
        IconKind::Bucket => {
            let body = [
                Pos2::new(c.x - w * 0.28, c.y - h * 0.05),
                Pos2::new(c.x + w * 0.05, c.y - h * 0.35),
                Pos2::new(c.x + w * 0.32, c.y - h * 0.05),
                Pos2::new(c.x - w * 0.02, c.y + h * 0.28),
            ];
            painter.add(egui::Shape::closed_line(body.to_vec(), stroke));
            painter.circle_filled(
                Pos2::new(rect.left() + w * 0.2, rect.bottom() - h * 0.18),
                w * 0.11,
                color,
            );
        }
        IconKind::Ruler => {
            let p0 = Pos2::new(rect.left() + w * 0.12, rect.bottom() - h * 0.12);
            let p1 = Pos2::new(rect.right() - w * 0.12, rect.top() + h * 0.12);
            painter.line_segment([p0, p1], Stroke::new(2.0, color));
            painter.circle_filled(p0, 2.2, color);
            painter.circle_filled(p1, 2.2, color);
        }
        IconKind::Eyedropper => {
            let tip = Pos2::new(rect.left() + w * 0.16, rect.bottom() - h * 0.16);
            let neck = Pos2::new(c.x + w * 0.12, c.y - h * 0.12);
            let cap = Pos2::new(rect.right() - w * 0.16, rect.top() + h * 0.16);
            painter.line_segment([tip, neck], stroke);
            painter.line_segment([neck, cap], Stroke::new(3.2, color));
        }
        IconKind::FitView => {
            let d = w * 0.22;
            for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                let corner = Pos2::new(c.x + sx * w * 0.36, c.y + sy * h * 0.36);
                painter.line_segment([corner, Pos2::new(corner.x - sx * d, corner.y)], stroke);
                painter.line_segment([corner, Pos2::new(corner.x, corner.y - sy * d)], stroke);
            }
        }
        IconKind::Undo => {
            let p0 = Pos2::new(rect.left() + w * 0.15, c.y);
            let p1 = Pos2::new(rect.right() - w * 0.15, c.y);
            painter.line_segment([p0, p1], stroke);
            painter.line_segment([p0, Pos2::new(p0.x + w * 0.25, p0.y - h * 0.25)], stroke);
            painter.line_segment([p0, Pos2::new(p0.x + w * 0.25, p0.y + h * 0.25)], stroke);
        }
        IconKind::Redo => {
            let p0 = Pos2::new(rect.left() + w * 0.15, c.y);
            let p1 = Pos2::new(rect.right() - w * 0.15, c.y);
            painter.line_segment([p0, p1], stroke);
            painter.line_segment([p1, Pos2::new(p1.x - w * 0.25, p1.y - h * 0.25)], stroke);
            painter.line_segment([p1, Pos2::new(p1.x - w * 0.25, p1.y + h * 0.25)], stroke);
        }
        IconKind::Plus => {
            painter.line_segment(
                [Pos2::new(c.x - w * 0.3, c.y), Pos2::new(c.x + w * 0.3, c.y)],
                stroke,
            );
            painter.line_segment(
                [Pos2::new(c.x, c.y - h * 0.3), Pos2::new(c.x, c.y + h * 0.3)],
                stroke,
            );
        }
        IconKind::Duplicate => {
            let r1 = Rect::from_min_size(
                rect.min + Vec2::new(w * 0.1, h * 0.1),
                Vec2::new(w * 0.52, h * 0.52),
            );
            let r2 = Rect::from_min_size(
                rect.min + Vec2::new(w * 0.34, h * 0.34),
                Vec2::new(w * 0.52, h * 0.52),
            );
            painter.rect_stroke(r1, 1.5, stroke, egui::StrokeKind::Middle);
            painter.rect_stroke(r2, 1.5, stroke, egui::StrokeKind::Middle);
        }
        IconKind::Trash => {
            let top = c.y - h * 0.24;
            painter.line_segment(
                [
                    Pos2::new(c.x - w * 0.32, top),
                    Pos2::new(c.x + w * 0.32, top),
                ],
                stroke,
            );
            let body = Rect::from_min_max(
                Pos2::new(c.x - w * 0.24, top),
                Pos2::new(c.x + w * 0.24, c.y + h * 0.34),
            );
            painter.rect_stroke(body, 1.0, stroke, egui::StrokeKind::Middle);
        }
        IconKind::ArrowUp => {
            painter.line_segment(
                [
                    Pos2::new(c.x, c.y - h * 0.28),
                    Pos2::new(c.x, c.y + h * 0.28),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x, c.y - h * 0.28),
                    Pos2::new(c.x - w * 0.24, c.y - h * 0.04),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x, c.y - h * 0.28),
                    Pos2::new(c.x + w * 0.24, c.y - h * 0.04),
                ],
                stroke,
            );
        }
        IconKind::ArrowDown => {
            painter.line_segment(
                [
                    Pos2::new(c.x, c.y - h * 0.28),
                    Pos2::new(c.x, c.y + h * 0.28),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x, c.y + h * 0.28),
                    Pos2::new(c.x - w * 0.24, c.y + h * 0.04),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x, c.y + h * 0.28),
                    Pos2::new(c.x + w * 0.24, c.y + h * 0.04),
                ],
                stroke,
            );
        }
        IconKind::EyeOpen => {
            painter.circle_stroke(c, w * 0.28, stroke);
            painter.circle_filled(c, w * 0.11, color);
        }
        IconKind::EyeClosed => {
            painter.line_segment(
                [Pos2::new(c.x - w * 0.3, c.y), Pos2::new(c.x + w * 0.3, c.y)],
                stroke,
            );
        }
        IconKind::Play => {
            let pts = vec![
                Pos2::new(c.x - w * 0.2, c.y - h * 0.32),
                Pos2::new(c.x + w * 0.32, c.y),
                Pos2::new(c.x - w * 0.2, c.y + h * 0.32),
            ];
            painter.add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
        }
        IconKind::Pause => {
            let bar_w = w * 0.18;
            let bar_h = h * 0.62;
            painter.rect_filled(
                Rect::from_center_size(Pos2::new(c.x - w * 0.16, c.y), Vec2::new(bar_w, bar_h)),
                1.0,
                color,
            );
            painter.rect_filled(
                Rect::from_center_size(Pos2::new(c.x + w * 0.16, c.y), Vec2::new(bar_w, bar_h)),
                1.0,
                color,
            );
        }
        IconKind::PrevFrame => {
            let pts = vec![
                Pos2::new(c.x + w * 0.24, c.y - h * 0.3),
                Pos2::new(c.x - w * 0.2, c.y),
                Pos2::new(c.x + w * 0.24, c.y + h * 0.3),
            ];
            painter.add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
            painter.line_segment(
                [
                    Pos2::new(c.x - w * 0.26, c.y - h * 0.3),
                    Pos2::new(c.x - w * 0.26, c.y + h * 0.3),
                ],
                stroke,
            );
        }
        IconKind::NextFrame => {
            let pts = vec![
                Pos2::new(c.x - w * 0.24, c.y - h * 0.3),
                Pos2::new(c.x + w * 0.2, c.y),
                Pos2::new(c.x - w * 0.24, c.y + h * 0.3),
            ];
            painter.add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
            painter.line_segment(
                [
                    Pos2::new(c.x + w * 0.26, c.y - h * 0.3),
                    Pos2::new(c.x + w * 0.26, c.y + h * 0.3),
                ],
                stroke,
            );
        }
        IconKind::OnionSkin => {
            painter.circle_stroke(
                Pos2::new(c.x - w * 0.12, c.y),
                w * 0.24,
                Stroke::new(1.5, Color32::from_rgb(220, 90, 90)),
            );
            painter.circle_stroke(
                Pos2::new(c.x + w * 0.12, c.y),
                w * 0.24,
                Stroke::new(1.5, color),
            );
        }
    }
}
