//! Crisp vector painter icons for tools, layers, and timeline controls.

use eframe::egui::{self, Color32, Pos2, Rect, Stroke, Vec2};

use crate::theme::{
    ACCENT_BLUE, ACCENT_ROW, BG_PANEL_DARK, BG_WIDGET, BG_WIDGET_HOVER, BORDER_SUBTLE, TEXT_MUTED,
    TEXT_PRIMARY,
};

/// Available vector icon glyphs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconKind {
    Move,
    RectSelect,
    Lasso,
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
    MirrorX,
    MirrorY,
    FitView,
    Undo,
    Redo,
    Plus,
    Duplicate,
    Trash,
    ArrowUp,
    ArrowDown,
    MergeDown,
    Lock,
    AlphaLock,
    Folder,
    ClipMask,
    EyeOpen,
    EyeClosed,
    Play,
    Pause,
    PrevFrame,
    NextFrame,
    OnionSkin,
    Settings,
    FlipView,
    RotateReset,
    History,
    Reference,
}

/// Draws a compact square icon button with flat studio chrome.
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
        BG_PANEL_DARK
    } else if selected {
        ACCENT_ROW
    } else if response.hovered() {
        BG_WIDGET_HOVER
    } else {
        BG_WIDGET
    };
    let border = if selected && enabled {
        Stroke::new(1.0, ACCENT_BLUE)
    } else {
        Stroke::new(1.0, BORDER_SUBTLE)
    };
    let fg = if !enabled {
        Color32::from_rgb(88, 94, 105)
    } else if selected {
        Color32::WHITE
    } else {
        TEXT_PRIMARY
    };

    ui.painter()
        .rect(rect, 2.0, bg, border, egui::StrokeKind::Inside);
    paint_icon(ui.painter(), rect.shrink(size * 0.24), icon, fg);
    response.on_hover_text(tooltip)
}

/// Draws a lightweight icon without button chrome (used inside layer rows and toolbars).
pub fn paint_icon(painter: &egui::Painter, rect: Rect, icon: IconKind, color: Color32) {
    let c = rect.center();
    let w = rect.width();
    let h = rect.height();
    let stroke = Stroke::new(1.5, color);

    match icon {
        IconKind::Move => {
            painter.line_segment(
                [
                    Pos2::new(c.x - w * 0.36, c.y),
                    Pos2::new(c.x + w * 0.36, c.y),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x, c.y - h * 0.36),
                    Pos2::new(c.x, c.y + h * 0.36),
                ],
                stroke,
            );
            let d = w * 0.14;
            for (dx, dy) in [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0)] {
                let tip = Pos2::new(c.x + dx * w * 0.38, c.y + dy * h * 0.38);
                if dx != 0.0 {
                    painter.line_segment([tip, Pos2::new(tip.x - dx * d, tip.y - d)], stroke);
                    painter.line_segment([tip, Pos2::new(tip.x - dx * d, tip.y + d)], stroke);
                } else {
                    painter.line_segment([tip, Pos2::new(tip.x - d, tip.y - dy * d)], stroke);
                    painter.line_segment([tip, Pos2::new(tip.x + d, tip.y - dy * d)], stroke);
                }
            }
        }
        IconKind::RectSelect => {
            let r = rect.shrink(w * 0.14);
            let dash = r.width() * 0.25;
            for p in [
                (r.left_top(), Vec2::X),
                (r.right_top(), -Vec2::X),
                (r.left_bottom(), Vec2::X),
                (r.right_bottom(), -Vec2::X),
            ] {
                painter.line_segment([p.0, p.0 + p.1 * dash], stroke);
            }
            for p in [
                (r.left_top(), Vec2::Y),
                (r.right_top(), Vec2::Y),
                (r.left_bottom(), -Vec2::Y),
                (r.right_bottom(), -Vec2::Y),
            ] {
                painter.line_segment([p.0, p.0 + p.1 * dash], stroke);
            }
        }
        IconKind::Lasso => {
            let oval = [
                Pos2::new(c.x - w * 0.32, c.y - h * 0.08),
                Pos2::new(c.x - w * 0.10, c.y - h * 0.32),
                Pos2::new(c.x + w * 0.28, c.y - h * 0.24),
                Pos2::new(c.x + w * 0.32, c.y + h * 0.06),
                Pos2::new(c.x + w * 0.02, c.y + h * 0.22),
                Pos2::new(c.x - w * 0.26, c.y + h * 0.14),
            ];
            painter.add(egui::Shape::closed_line(oval.to_vec(), stroke));
            painter.line_segment(
                [
                    Pos2::new(c.x - w * 0.06, c.y + h * 0.20),
                    Pos2::new(c.x - w * 0.18, c.y + h * 0.40),
                ],
                stroke,
            );
        }
        IconKind::MagicWand => {
            painter.line_segment(
                [
                    Pos2::new(c.x - w * 0.34, c.y + h * 0.34),
                    Pos2::new(c.x + w * 0.08, c.y - h * 0.08),
                ],
                Stroke::new(2.0, color),
            );
            let tip = Pos2::new(c.x + w * 0.18, c.y - h * 0.18);
            painter.line_segment(
                [
                    tip - Vec2::new(w * 0.18, 0.0),
                    tip + Vec2::new(w * 0.18, 0.0),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    tip - Vec2::new(0.0, h * 0.18),
                    tip + Vec2::new(0.0, h * 0.18),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    tip - Vec2::new(w * 0.12, h * 0.12),
                    tip + Vec2::new(w * 0.12, h * 0.12),
                ],
                Stroke::new(1.1, color),
            );
            painter.line_segment(
                [
                    tip + Vec2::new(-w * 0.12, h * 0.12),
                    tip + Vec2::new(w * 0.12, -h * 0.12),
                ],
                Stroke::new(1.1, color),
            );
        }
        IconKind::MergeDown => {
            painter.line_segment(
                [
                    Pos2::new(c.x, c.y - h * 0.32),
                    Pos2::new(c.x, c.y + h * 0.14),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x, c.y + h * 0.14),
                    Pos2::new(c.x - w * 0.2, c.y - h * 0.04),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x, c.y + h * 0.14),
                    Pos2::new(c.x + w * 0.2, c.y - h * 0.04),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x - w * 0.32, c.y + h * 0.32),
                    Pos2::new(c.x + w * 0.32, c.y + h * 0.32),
                ],
                stroke,
            );
        }
        IconKind::Lock => {
            let body = Rect::from_min_max(
                Pos2::new(c.x - w * 0.26, c.y - h * 0.04),
                Pos2::new(c.x + w * 0.26, c.y + h * 0.34),
            );
            painter.rect_stroke(body, 1.0, stroke, egui::StrokeKind::Middle);
            painter.circle_stroke(Pos2::new(c.x, c.y - h * 0.16), w * 0.16, stroke);
        }
        IconKind::AlphaLock => {
            let r = rect.shrink(w * 0.16);
            painter.rect_stroke(r, 1.0, stroke, egui::StrokeKind::Middle);
            let q = r.width() * 0.5;
            painter.rect_filled(Rect::from_min_size(r.min, Vec2::splat(q)), 0.0, color);
            painter.rect_filled(
                Rect::from_min_size(r.min + Vec2::splat(q), Vec2::splat(q)),
                0.0,
                color,
            );
        }
        IconKind::Brush => {
            let p_tip = Pos2::new(rect.left() + w * 0.14, rect.bottom() - h * 0.14);
            let p_ferrule = Pos2::new(c.x - w * 0.06, c.y + h * 0.06);
            let p_end = Pos2::new(rect.right() - w * 0.12, rect.top() + h * 0.12);
            painter.line_segment([p_ferrule, p_end], Stroke::new(2.4, color));
            let nib = vec![
                p_tip,
                Pos2::new(p_ferrule.x - w * 0.08, p_ferrule.y - h * 0.10),
                Pos2::new(p_ferrule.x + w * 0.10, p_ferrule.y + h * 0.08),
            ];
            painter.add(egui::Shape::convex_polygon(nib, color, Stroke::NONE));
        }
        IconKind::Smudge => {
            painter.circle_stroke(Pos2::new(c.x - w * 0.14, c.y + h * 0.12), w * 0.16, stroke);
            painter.line_segment(
                [
                    Pos2::new(c.x - w * 0.04, c.y - h * 0.02),
                    Pos2::new(c.x + w * 0.34, c.y - h * 0.28),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x + w * 0.02, c.y + h * 0.12),
                    Pos2::new(c.x + w * 0.34, c.y - h * 0.10),
                ],
                Stroke::new(1.1, color),
            );
        }
        IconKind::Gradient => {
            let r = rect.shrink(w * 0.16);
            painter.rect_stroke(r, 1.0, stroke, egui::StrokeKind::Middle);
            painter.rect_filled(
                Rect::from_min_max(r.min, Pos2::new(r.center().x, r.bottom())),
                0.0,
                color,
            );
            painter.line_segment(
                [
                    Pos2::new(r.center().x + w * 0.12, r.top() + 2.0),
                    Pos2::new(r.center().x + w * 0.12, r.bottom() - 2.0),
                ],
                Stroke::new(1.0, color),
            );
        }
        IconKind::Shape => {
            let r = Rect::from_min_size(
                Pos2::new(c.x - w * 0.34, c.y - h * 0.34),
                Vec2::splat(w * 0.44),
            );
            painter.rect_stroke(r, 1.0, stroke, egui::StrokeKind::Middle);
            painter.circle_stroke(Pos2::new(c.x + w * 0.14, c.y + h * 0.14), w * 0.22, stroke);
        }
        IconKind::Eraser => {
            let body = vec![
                Pos2::new(c.x - w * 0.36, c.y + h * 0.08),
                Pos2::new(c.x - w * 0.04, c.y - h * 0.30),
                Pos2::new(c.x + w * 0.36, c.y - h * 0.04),
                Pos2::new(c.x + w * 0.04, c.y + h * 0.34),
            ];
            painter.add(egui::Shape::closed_line(body, stroke));
            painter.line_segment(
                [
                    Pos2::new(c.x - w * 0.18, c.y - h * 0.12),
                    Pos2::new(c.x + w * 0.18, c.y + h * 0.14),
                ],
                stroke,
            );
        }
        IconKind::Bucket => {
            let cup = vec![
                Pos2::new(c.x - w * 0.30, c.y - h * 0.02),
                Pos2::new(c.x + w * 0.04, c.y - h * 0.34),
                Pos2::new(c.x + w * 0.32, c.y - h * 0.06),
                Pos2::new(c.x - w * 0.02, c.y + h * 0.26),
            ];
            painter.add(egui::Shape::closed_line(cup, stroke));
            painter.line_segment(
                [
                    Pos2::new(c.x - w * 0.12, c.y - h * 0.20),
                    Pos2::new(c.x - w * 0.12, c.y - h * 0.38),
                ],
                stroke,
            );
            painter.circle_filled(
                Pos2::new(rect.left() + w * 0.16, rect.bottom() - h * 0.16),
                w * 0.11,
                color,
            );
        }
        IconKind::Ruler => {
            let p0 = Pos2::new(rect.left() + w * 0.12, rect.bottom() - h * 0.14);
            let p1 = Pos2::new(rect.right() - w * 0.12, rect.top() + h * 0.14);
            painter.line_segment([p0, p1], Stroke::new(1.8, color));
            painter.circle_filled(p0, 2.0, color);
            painter.circle_filled(p1, 2.0, color);
            for t in [0.33, 0.66] {
                let p = p0.lerp(p1, t);
                painter.line_segment(
                    [p, p + Vec2::new(-w * 0.08, -h * 0.08)],
                    Stroke::new(1.2, color),
                );
            }
        }
        IconKind::Eyedropper => {
            let tip = Pos2::new(rect.left() + w * 0.15, rect.bottom() - h * 0.15);
            let neck = Pos2::new(c.x + w * 0.08, c.y - h * 0.08);
            let cap = Pos2::new(rect.right() - w * 0.14, rect.top() + h * 0.14);
            painter.line_segment([tip, neck], stroke);
            painter.line_segment([neck, cap], Stroke::new(3.0, color));
            painter.line_segment(
                [
                    Pos2::new(neck.x - w * 0.10, neck.y - h * 0.10),
                    Pos2::new(neck.x + w * 0.10, neck.y + h * 0.10),
                ],
                stroke,
            );
        }
        IconKind::Text => {
            let top = rect.top() + h * 0.18;
            let bot = rect.bottom() - h * 0.16;
            painter.line_segment(
                [
                    Pos2::new(rect.left() + w * 0.18, top),
                    Pos2::new(rect.right() - w * 0.18, top),
                ],
                Stroke::new(2.0, color),
            );
            painter.line_segment(
                [Pos2::new(c.x, top), Pos2::new(c.x, bot)],
                Stroke::new(2.0, color),
            );
            painter.line_segment(
                [
                    Pos2::new(c.x - w * 0.16, bot),
                    Pos2::new(c.x + w * 0.16, bot),
                ],
                stroke,
            );
        }
        IconKind::MirrorX => {
            painter.line_segment(
                [
                    Pos2::new(c.x, rect.top() + h * 0.1),
                    Pos2::new(c.x, rect.bottom() - h * 0.1),
                ],
                Stroke::new(1.2, ACCENT_BLUE),
            );
            let left_tri = vec![
                Pos2::new(c.x - w * 0.12, c.y),
                Pos2::new(rect.left() + w * 0.14, c.y - h * 0.24),
                Pos2::new(rect.left() + w * 0.14, c.y + h * 0.24),
            ];
            let right_tri = vec![
                Pos2::new(c.x + w * 0.12, c.y),
                Pos2::new(rect.right() - w * 0.14, c.y - h * 0.24),
                Pos2::new(rect.right() - w * 0.14, c.y + h * 0.24),
            ];
            painter.add(egui::Shape::convex_polygon(left_tri, color, Stroke::NONE));
            painter.add(egui::Shape::closed_line(right_tri, stroke));
        }
        IconKind::MirrorY => {
            painter.line_segment(
                [
                    Pos2::new(rect.left() + w * 0.1, c.y),
                    Pos2::new(rect.right() - w * 0.1, c.y),
                ],
                Stroke::new(1.2, ACCENT_BLUE),
            );
            let top_tri = vec![
                Pos2::new(c.x, c.y - h * 0.12),
                Pos2::new(c.x - w * 0.24, rect.top() + h * 0.14),
                Pos2::new(c.x + w * 0.24, rect.top() + h * 0.14),
            ];
            let bot_tri = vec![
                Pos2::new(c.x, c.y + h * 0.12),
                Pos2::new(c.x - w * 0.24, rect.bottom() - h * 0.14),
                Pos2::new(c.x + w * 0.24, rect.bottom() - h * 0.14),
            ];
            painter.add(egui::Shape::convex_polygon(top_tri, color, Stroke::NONE));
            painter.add(egui::Shape::closed_line(bot_tri, stroke));
        }
        IconKind::FitView => {
            let d = w * 0.24;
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
            painter.line_segment([p0, Pos2::new(p0.x + w * 0.24, p0.y - h * 0.24)], stroke);
            painter.line_segment([p0, Pos2::new(p0.x + w * 0.24, p0.y + h * 0.24)], stroke);
        }
        IconKind::Redo => {
            let p0 = Pos2::new(rect.left() + w * 0.15, c.y);
            let p1 = Pos2::new(rect.right() - w * 0.15, c.y);
            painter.line_segment([p0, p1], stroke);
            painter.line_segment([p1, Pos2::new(p1.x - w * 0.24, p1.y - h * 0.24)], stroke);
            painter.line_segment([p1, Pos2::new(p1.x - w * 0.24, p1.y + h * 0.24)], stroke);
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
            painter.rect_stroke(r1, 1.0, stroke, egui::StrokeKind::Middle);
            painter.rect_stroke(r2, 1.0, stroke, egui::StrokeKind::Middle);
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
            painter.line_segment(
                [
                    Pos2::new(c.x - w * 0.12, top - h * 0.10),
                    Pos2::new(c.x + w * 0.12, top - h * 0.10),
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
                Stroke::new(1.5, TEXT_MUTED),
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
            painter.circle_stroke(Pos2::new(c.x + w * 0.12, c.y), w * 0.24, stroke);
        }
        IconKind::Folder => {
            let folder_body = Rect::from_min_max(
                Pos2::new(c.x - w * 0.36, c.y - h * 0.22),
                Pos2::new(c.x + w * 0.36, c.y + h * 0.30),
            );
            let tab = Rect::from_min_max(
                Pos2::new(c.x - w * 0.36, c.y - h * 0.34),
                Pos2::new(c.x - w * 0.02, c.y - h * 0.22),
            );
            painter.rect_filled(tab, 1.5, color);
            painter.rect_stroke(folder_body, 1.5, stroke, egui::StrokeKind::Middle);
        }
        IconKind::ClipMask => {
            // Down-right clip arrow next to stacked square
            let sq = Rect::from_min_max(
                Pos2::new(c.x + w * 0.04, c.y - h * 0.30),
                Pos2::new(c.x + w * 0.36, c.y + h * 0.14),
            );
            painter.rect_stroke(sq, 1.0, stroke, egui::StrokeKind::Middle);
            let p0 = Pos2::new(c.x - w * 0.34, c.y - h * 0.10);
            let p1 = Pos2::new(c.x - w * 0.34, c.y + h * 0.28);
            let p2 = Pos2::new(c.x + w * 0.10, c.y + h * 0.28);
            painter.line_segment([p0, p1], stroke);
            painter.line_segment([p1, p2], stroke);
            painter.line_segment([p2, p2 - Vec2::new(w * 0.14, h * 0.12)], stroke);
            painter.line_segment([p2, p2 + Vec2::new(-w * 0.14, h * 0.12)], stroke);
        }
        IconKind::Settings => {
            painter.circle_stroke(c, w * 0.24, stroke);
            painter.circle_filled(c, w * 0.08, color);
            for i in 0..6 {
                let a = (i as f32) * std::f32::consts::TAU / 6.0;
                let dir = Vec2::new(a.cos(), a.sin());
                painter.line_segment([c + dir * (w * 0.25), c + dir * (w * 0.40)], stroke);
            }
        }
        IconKind::FlipView => {
            // Left outline triangle & right filled triangle across a vertical axis
            painter.line_segment(
                [
                    Pos2::new(c.x, c.y - h * 0.34),
                    Pos2::new(c.x, c.y + h * 0.34),
                ],
                stroke,
            );
            let left = vec![
                Pos2::new(c.x - w * 0.36, c.y + h * 0.24),
                Pos2::new(c.x - w * 0.08, c.y - h * 0.24),
                Pos2::new(c.x - w * 0.08, c.y + h * 0.24),
            ];
            painter.add(egui::Shape::closed_line(left, stroke));
            let right = vec![
                Pos2::new(c.x + w * 0.08, c.y - h * 0.24),
                Pos2::new(c.x + w * 0.36, c.y + h * 0.24),
                Pos2::new(c.x + w * 0.08, c.y + h * 0.24),
            ];
            painter.add(egui::Shape::convex_polygon(right, color, Stroke::NONE));
        }
        IconKind::RotateReset => {
            // Circular CCW arc + arrowhead
            let r = w * 0.28;
            let pts: Vec<Pos2> = (0..=16)
                .map(|i| {
                    let a = -0.35 + (i as f32 / 16.0) * std::f32::consts::TAU * 0.72;
                    Pos2::new(c.x + a.cos() * r, c.y + a.sin() * r)
                })
                .collect();
            if let Some(&tip) = pts.last() {
                painter.add(egui::Shape::line(pts, stroke));
                painter.line_segment([tip, tip + Vec2::new(w * 0.14, -h * 0.06)], stroke);
                painter.line_segment([tip, tip + Vec2::new(w * 0.02, h * 0.14)], stroke);
            }
        }
        IconKind::History => {
            // Clock / time-travel dial with reverse arc
            let r = w * 0.30;
            painter.circle_stroke(c, r, stroke);
            painter.line_segment([c, Pos2::new(c.x, c.y - r * 0.55)], stroke);
            painter.line_segment([c, Pos2::new(c.x + r * 0.45, c.y + r * 0.20)], stroke);
        }
        IconKind::Reference => {
            // Picture frame with tiny mountain/sun icon
            let fr = Rect::from_center_size(c, Vec2::new(w * 0.68, h * 0.56));
            painter.rect_stroke(fr, 1.5, stroke, egui::StrokeKind::Middle);
            painter.circle_filled(Pos2::new(c.x - w * 0.16, c.y - h * 0.08), w * 0.07, color);
            let mtn = vec![
                Pos2::new(fr.left() + 2.0, fr.bottom() - 2.0),
                Pos2::new(c.x - w * 0.04, c.y - h * 0.04),
                Pos2::new(c.x + w * 0.08, c.y + h * 0.10),
                Pos2::new(c.x + w * 0.18, c.y - h * 0.08),
                Pos2::new(fr.right() - 2.0, fr.bottom() - 2.0),
            ];
            painter.add(egui::Shape::line(mtn, stroke));
        }
    }
}
