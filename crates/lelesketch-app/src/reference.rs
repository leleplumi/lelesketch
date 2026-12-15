//! Floating reference image viewer with pan/zoom, window transparency, grayscale, and color picking.

use eframe::egui::{self, Color32, Pos2, Rect, Sense, Stroke, TextureOptions, Vec2};
use lelesketch_core::{CanvasBuffer, Language, Rgba, TextKey, decode_image_bytes};

use crate::clipboard::OsClipboardBridge;
use crate::theme;

/// State for the optional floating reference image panel.
pub(crate) struct ReferenceImageState {
    pub(crate) buffer: Option<CanvasBuffer>,
    texture: Option<egui::TextureHandle>,
    grayscale_tex: Option<egui::TextureHandle>,
    pub(crate) zoom: f32,
    pub(crate) pan: Vec2,
    pub(crate) grayscale: bool,
    pub(crate) opacity: f32,
    pub(crate) window_opacity: f32,
    pub(crate) pick_mode: bool,
}

impl Default for ReferenceImageState {
    fn default() -> Self {
        Self {
            buffer: None,
            texture: None,
            grayscale_tex: None,
            zoom: 1.0,
            pan: Vec2::ZERO,
            grayscale: false,
            opacity: 1.0,
            window_opacity: 0.94,
            pick_mode: false,
        }
    }
}

impl ReferenceImageState {
    pub(crate) fn set_image(&mut self, buf: CanvasBuffer) {
        self.buffer = Some(buf);
        self.texture = None;
        self.grayscale_tex = None;
        self.zoom = 1.0;
        self.pan = Vec2::ZERO;
    }

    pub(crate) fn clear(&mut self) {
        self.buffer = None;
        self.texture = None;
        self.grayscale_tex = None;
        self.zoom = 1.0;
        self.pan = Vec2::ZERO;
        self.pick_mode = false;
    }

    fn ensure_textures(&mut self, ctx: &egui::Context) {
        let Some(buf) = &self.buffer else {
            return;
        };
        let w = buf.width() as usize;
        let h = buf.height() as usize;
        if self.texture.is_none() {
            let img = egui::ColorImage::from_rgba_unmultiplied([w, h], buf.as_bytes());
            self.texture = Some(ctx.load_texture("ref_image_color", img, TextureOptions::LINEAR));
        }
        if self.grayscale && self.grayscale_tex.is_none() {
            let src = buf.as_bytes();
            let mut gray = Vec::with_capacity(src.len());
            let (chunks, _) = src.as_chunks::<4>();
            for px in chunks {
                let luma =
                    ((u32::from(px[0]) * 77 + u32::from(px[1]) * 150 + u32::from(px[2]) * 29) >> 8)
                        as u8;
                gray.extend_from_slice(&[luma, luma, luma, px[3]]);
            }
            let img = egui::ColorImage::from_rgba_unmultiplied([w, h], &gray);
            self.grayscale_tex =
                Some(ctx.load_texture("ref_image_gray", img, TextureOptions::LINEAR));
        }
    }

    /// Renders the floating reference window and returns a picked RGBA color when sampled.
    pub(crate) fn render_window(
        &mut self,
        ctx: &egui::Context,
        open: &mut bool,
        language: Language,
        os_clipboard: &mut OsClipboardBridge,
        eyedropper_tool_active: bool,
    ) -> Option<Rgba> {
        if !*open {
            return None;
        }
        let mut is_open = *open;
        let mut picked_color = None;

        let win_alpha = self.window_opacity.clamp(0.15, 1.0);
        let max_win_size = (ctx.content_rect().size() * 0.85).max(Vec2::new(260.0, 240.0));
        let frame_fill = theme::bg_panel().gamma_multiply(win_alpha);
        let frame_stroke = Stroke::new(
            1.0,
            theme::border_subtle().gamma_multiply(win_alpha.max(0.35)),
        );

        egui::Window::new(language.text(TextKey::ReferencePanel))
            .open(&mut is_open)
            .resizable(true)
            .collapsible(true)
            .constrain(true)
            .default_size(Vec2::new(290.0, 310.0))
            .min_size(Vec2::new(230.0, 210.0))
            .max_size(max_win_size)
            .frame(
                egui::Frame::NONE
                    .fill(frame_fill)
                    .stroke(frame_stroke)
                    .inner_margin(egui::Margin::same(8)),
            )
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .small_button(language.text(TextKey::LoadReference))
                        .clicked()
                        && let Some(path) = rfd::FileDialog::new()
                            .add_filter("Images", &["png", "jpg", "jpeg", "webp", "gif"])
                            .pick_file()
                        && let Ok(bytes) = std::fs::read(&path)
                        && let Ok(buf) = decode_image_bytes(&bytes)
                    {
                        self.set_image(buf);
                    }
                    if ui
                        .small_button(language.text(TextKey::PasteReference))
                        .clicked()
                        && let Some((buf, _)) = os_clipboard.read_image()
                    {
                        self.set_image(buf);
                    }
                    if self.buffer.is_some() {
                        if ui
                            .selectable_label(self.pick_mode, language.text(TextKey::RefPickColor))
                            .clicked()
                        {
                            self.pick_mode = !self.pick_mode;
                        }
                        if ui
                            .small_button(language.text(TextKey::ResetRefView))
                            .clicked()
                        {
                            self.zoom = 1.0;
                            self.pan = Vec2::ZERO;
                        }
                        if ui
                            .small_button(language.text(TextKey::ClearReference))
                            .clicked()
                        {
                            self.clear();
                        }
                    }
                });

                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(language.text(TextKey::RefWindowOpacity))
                            .size(11.0)
                            .color(theme::text_muted()),
                    );
                    ui.add_sized(
                        Vec2::new(68.0, 18.0),
                        egui::Slider::new(&mut self.window_opacity, 0.15..=1.0).show_value(false),
                    );
                    if self.buffer.is_some() {
                        ui.label(
                            egui::RichText::new(language.text(TextKey::Opacity))
                                .size(11.0)
                                .color(theme::text_muted()),
                        );
                        ui.add_sized(
                            Vec2::new(68.0, 18.0),
                            egui::Slider::new(&mut self.opacity, 0.15..=1.0).show_value(false),
                        );
                    }
                });

                if self.buffer.is_some() {
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut self.grayscale, language.text(TextKey::RefGrayscale));
                    });
                }

                // Strictly reserve bottom footer height so the window never grows vertically each frame.
                let footer_reserve = ui.spacing().item_spacing.y + 16.0;
                let avail = ui.available_size();
                let view_w = avail.x.max(120.0);
                let view_h = (avail.y - footer_reserve).clamp(96.0, max_win_size.y);
                let (view_rect, resp) =
                    ui.allocate_exact_size(Vec2::new(view_w, view_h), Sense::click_and_drag());
                ui.painter().rect_filled(
                    view_rect,
                    2.0,
                    theme::bg_panel_dark().gamma_multiply(win_alpha),
                );
                ui.painter()
                    .rect_stroke(view_rect, 2.0, frame_stroke, egui::StrokeKind::Inside);

                self.ensure_textures(ctx);

                let tex_id = if self.grayscale {
                    self.grayscale_tex
                        .as_ref()
                        .or(self.texture.as_ref())
                        .map(egui::TextureHandle::id)
                } else {
                    self.texture.as_ref().map(egui::TextureHandle::id)
                };

                if let (Some(buf), Some(tid)) = (&self.buffer, tex_id) {
                    let iw = buf.width().max(1) as f32;
                    let ih = buf.height().max(1) as f32;
                    let base = ((view_rect.width() - 8.0) / iw)
                        .min((view_rect.height() - 8.0) / ih)
                        .max(0.05);

                    if resp.hovered() {
                        let sy = ctx.input(|i| i.smooth_scroll_delta.y);
                        if sy.abs() > 0.01 {
                            let factor = 1.003_f32.powf(sy).clamp(0.75, 1.35);
                            self.zoom = (self.zoom * factor).clamp(0.25, 16.0);
                        }
                    }

                    let (alt_down, primary_down, secondary_down) = ctx.input(|i| {
                        (
                            i.modifiers.alt,
                            i.pointer.primary_down(),
                            i.pointer.secondary_down(),
                        )
                    });
                    let pick_active = self.pick_mode || eyedropper_tool_active || alt_down;

                    if (!pick_active && resp.dragged_by(egui::PointerButton::Primary))
                        || resp.dragged_by(egui::PointerButton::Middle)
                    {
                        self.pan += resp.drag_delta();
                    }

                    let scale = base * self.zoom;
                    let draw_size = Vec2::new(iw * scale, ih * scale);
                    let img_rect = Rect::from_center_size(view_rect.center() + self.pan, draw_size);
                    let img_alpha =
                        (self.opacity * win_alpha * 255.0).round().clamp(0.0, 255.0) as u8;
                    ui.painter_at(view_rect).image(
                        tid,
                        img_rect,
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        Color32::from_rgba_unmultiplied(255, 255, 255, img_alpha),
                    );

                    if resp.hovered() && (pick_active || secondary_down) {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
                    }

                    let pick_primary = pick_active
                        && (resp.clicked() || (primary_down && resp.is_pointer_button_down_on()));
                    let pick_secondary = resp.secondary_clicked()
                        || (secondary_down && resp.is_pointer_button_down_on());
                    if (pick_primary || pick_secondary)
                        && let Some(pos) = resp.interact_pointer_pos().or_else(|| resp.hover_pos())
                        && img_rect.contains(pos)
                    {
                        let px = ((pos.x - img_rect.min.x) / scale).floor() as i32;
                        let py = ((pos.y - img_rect.min.y) / scale).floor() as i32;
                        if px >= 0
                            && py >= 0
                            && (px as u32) < buf.width()
                            && (py as u32) < buf.height()
                            && let Some(c) = buf.pixel(px as u32, py as u32)
                        {
                            picked_color = Some(c);
                            let preview_c = Color32::from_rgba_unmultiplied(c.r, c.g, c.b, 255);
                            ui.painter_at(view_rect).circle(
                                pos,
                                9.0,
                                preview_c,
                                Stroke::new(1.5, theme::accent()),
                            );
                        }
                    }
                } else {
                    ui.painter().text(
                        view_rect.center(),
                        egui::Align2::CENTER_CENTER,
                        language.text(TextKey::LoadReference),
                        egui::FontId::proportional(11.5),
                        theme::text_muted(),
                    );
                }

                let (hint_rect, _) =
                    ui.allocate_exact_size(Vec2::new(view_w, 14.0), Sense::hover());
                ui.painter_at(hint_rect).text(
                    Pos2::new(hint_rect.left(), hint_rect.center().y),
                    egui::Align2::LEFT_CENTER,
                    language.text(TextKey::RefPickHint),
                    egui::FontId::proportional(10.0),
                    theme::text_muted(),
                );
            });

        *open = is_open;
        picked_color
    }
}
