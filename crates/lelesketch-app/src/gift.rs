//! Private gift-edition welcome letter modal compiled only with `--features gift-edition`.

use std::time::{Duration, Instant};

use eframe::egui::{self, Color32, CornerRadius, Sense, Stroke, Vec2};
use lelesketch_core::decode_image_bytes;

use crate::theme::{BG_PANEL, BG_PANEL_DARK, BORDER_SUBTLE, TEXT_MUTED, TEXT_PRIMARY};

const LOCK_DURATION_SECS: f32 = 10.0;
const ACCENT_ROSE: Color32 = Color32::from_rgb(225, 118, 156);
const ACCENT_ROSE_BTN: Color32 = Color32::from_rgb(186, 68, 112);

const LETTER_PART_1: &str = include_str!("../gift/letter_part1.txt");
const LETTER_PART_2: &str = include_str!("../gift/letter_part2.txt");
const IMG_CECIENOELLE: &[u8] = include_bytes!("../gift/cecienoelle.png");
const IMG_NOMESJUNTINHOS: &[u8] = include_bytes!("../gift/nomesjuntinhos.png");

pub(crate) struct GiftModalState {
    pub(crate) open: bool,
    started_at: Option<Instant>,
    locked_wait: bool,
    tex_cecienoelle: Option<egui::TextureHandle>,
    tex_nomesjuntinhos: Option<egui::TextureHandle>,
}

impl GiftModalState {
    pub(crate) fn new(seen_before: bool) -> Self {
        if !seen_before {
            Self {
                open: true,
                started_at: Some(Instant::now()),
                locked_wait: true,
                tex_cecienoelle: None,
                tex_nomesjuntinhos: None,
            }
        } else {
            Self {
                open: false,
                started_at: None,
                locked_wait: false,
                tex_cecienoelle: None,
                tex_nomesjuntinhos: None,
            }
        }
    }

    pub(crate) fn reopen(&mut self) {
        self.open = true;
        self.locked_wait = false;
        self.started_at = None;
    }

    fn ensure_textures(&mut self, ctx: &egui::Context) {
        if self.tex_cecienoelle.is_none() {
            self.tex_cecienoelle = load_embedded_texture(ctx, "gift_cecienoelle", IMG_CECIENOELLE);
        }
        if self.tex_nomesjuntinhos.is_none() {
            self.tex_nomesjuntinhos =
                load_embedded_texture(ctx, "gift_nomesjuntinhos", IMG_NOMESJUNTINHOS);
        }
    }

    /// Renders the welcome letter modal. Returns `true` when the user confirms and closes it.
    pub(crate) fn render(&mut self, ctx: &egui::Context) -> bool {
        if !self.open {
            return false;
        }
        self.ensure_textures(ctx);

        let screen_rect = ctx.content_rect();
        let card_w = (screen_rect.width() - 48.0).clamp(320.0, 560.0);
        let card_h = (screen_rect.height() - 56.0).clamp(300.0, 680.0);

        let (progress, remaining_secs, can_close) = if self.locked_wait {
            let elapsed = self
                .started_at
                .get_or_insert_with(Instant::now)
                .elapsed()
                .as_secs_f32();
            let rem = (LOCK_DURATION_SECS - elapsed).max(0.0);
            let prog = (elapsed / LOCK_DURATION_SECS).clamp(0.0, 1.0);
            if rem > 0.0 {
                ctx.request_repaint_after(Duration::from_millis(100));
            }
            (prog, rem, rem <= 0.0)
        } else {
            (1.0, 0.0, true)
        };

        // Dark blocking backdrop so clicks behind do not interact with the studio.
        egui::Area::new(egui::Id::NULL.with("gift_letter_backdrop"))
            .order(egui::Order::Foreground)
            .fixed_pos(screen_rect.min)
            .show(ctx, |ui| {
                let (_, resp) = ui.allocate_exact_size(screen_rect.size(), Sense::click());
                ui.painter()
                    .rect_filled(resp.rect, 0.0, Color32::from_black_alpha(205));
            });

        let mut confirmed = false;

        egui::Area::new(egui::Id::NULL.with("gift_letter_card"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                egui::Frame::NONE
                    .fill(BG_PANEL)
                    .stroke(Stroke::new(1.5, ACCENT_ROSE))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(egui::Margin::same(18))
                    .show(ui, |ui| {
                        ui.set_width(card_w);
                        ui.vertical_centered(|ui| {
                            ui.label(
                                egui::RichText::new("♥  Para você  ♥")
                                    .strong()
                                    .size(16.0)
                                    .color(ACCENT_ROSE),
                            );
                        });
                        ui.add_space(6.0);
                        ui.separator();
                        ui.add_space(6.0);

                        egui::Frame::NONE
                            .fill(BG_PANEL_DARK)
                            .stroke(Stroke::new(1.0, BORDER_SUBTLE))
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(egui::Margin::same(14))
                            .show(ui, |ui| {
                                let scroll_h = (card_h - 150.0).max(160.0);
                                egui::ScrollArea::vertical()
                                    .id_salt("gift_letter_scroll")
                                    .max_height(scroll_h)
                                    .show(ui, |ui| {
                                        let max_img_w = (ui.available_width() - 12.0).max(180.0);

                                        if let Some(tex) = &self.tex_cecienoelle {
                                            paint_centered_image(ui, tex, max_img_w.min(360.0));
                                            ui.add_space(12.0);
                                        }

                                        ui.label(
                                            egui::RichText::new(LETTER_PART_1)
                                                .size(13.5)
                                                .color(TEXT_PRIMARY),
                                        );

                                        ui.add_space(12.0);
                                        if let Some(tex) = &self.tex_nomesjuntinhos {
                                            paint_centered_image(ui, tex, max_img_w.min(430.0));
                                            ui.add_space(12.0);
                                        }

                                        ui.label(
                                            egui::RichText::new(LETTER_PART_2)
                                                .size(13.5)
                                                .color(TEXT_PRIMARY),
                                        );
                                        ui.add_space(4.0);
                                    });
                            });

                        ui.add_space(12.0);

                        if self.locked_wait {
                            let bar_w = ui.available_width();
                            let (bar_rect, _) =
                                ui.allocate_exact_size(Vec2::new(bar_w, 4.0), Sense::hover());
                            ui.painter()
                                .rect_filled(bar_rect, 2.0, Color32::from_rgb(44, 46, 54));
                            let fill_w = (bar_rect.width() * progress).max(0.0);
                            if fill_w > 0.0 {
                                let fill_rect = egui::Rect::from_min_size(
                                    bar_rect.min,
                                    Vec2::new(fill_w, bar_rect.height()),
                                );
                                ui.painter().rect_filled(fill_rect, 2.0, ACCENT_ROSE);
                            }
                            ui.add_space(10.0);
                        }

                        ui.horizontal(|ui| {
                            if self.locked_wait && !can_close {
                                let secs_left = remaining_secs.ceil() as u32;
                                ui.label(
                                    egui::RichText::new(format!(
                                        "Aguarde {secs_left}s antes de continuar..."
                                    ))
                                    .size(11.5)
                                    .color(TEXT_MUTED),
                                );
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let btn_label = if !can_close {
                                        format!(
                                            "Leia com calma ({}s)",
                                            remaining_secs.ceil() as u32
                                        )
                                    } else if self.locked_wait {
                                        "Li tudo, começar a desenhar ♥".to_owned()
                                    } else {
                                        "Fechar cartinha ♥".to_owned()
                                    };
                                    let btn = if can_close {
                                        egui::Button::new(
                                            egui::RichText::new(btn_label)
                                                .strong()
                                                .color(Color32::WHITE),
                                        )
                                        .fill(ACCENT_ROSE_BTN)
                                        .min_size(Vec2::new(190.0, 30.0))
                                    } else {
                                        egui::Button::new(btn_label)
                                            .min_size(Vec2::new(190.0, 30.0))
                                    };
                                    if ui.add_enabled(can_close, btn).clicked() {
                                        confirmed = true;
                                    }
                                },
                            );
                        });
                    });
            });

        if confirmed {
            self.open = false;
            self.locked_wait = false;
        }
        confirmed
    }
}

fn load_embedded_texture(
    ctx: &egui::Context,
    name: &str,
    bytes: &[u8],
) -> Option<egui::TextureHandle> {
    let buf = decode_image_bytes(bytes).ok()?;
    let img = egui::ColorImage::from_rgba_unmultiplied(
        [buf.width() as usize, buf.height() as usize],
        buf.as_bytes(),
    );
    Some(ctx.load_texture(name, img, egui::TextureOptions::LINEAR))
}

fn paint_centered_image(ui: &mut egui::Ui, tex: &egui::TextureHandle, max_w: f32) {
    let raw = tex.resolution_vec2();
    if raw.x <= 0.0 || raw.y <= 0.0 {
        return;
    }
    let scale = (max_w / raw.x).min(1.0);
    let display_size = Vec2::new(raw.x * scale, raw.y * scale);
    ui.vertical_centered(|ui| {
        let img = egui::Image::new((tex.id(), display_size)).corner_radius(CornerRadius::same(6));
        ui.add(img);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gift_assets_embed_and_decode() {
        assert!(LETTER_PART_1.starts_with("OOIIII MEU AMOR"));
        assert!(LETTER_PART_2.contains("@leleplumi, sua namorada <3"));
        let img1 = decode_image_bytes(IMG_CECIENOELLE).expect("cecienoelle image decodes");
        let img2 = decode_image_bytes(IMG_NOMESJUNTINHOS).expect("nomesjuntinhos image decodes");
        assert!(img1.width() > 0 && img1.height() > 0);
        assert!(img2.width() > 0 && img2.height() > 0);
    }
}
