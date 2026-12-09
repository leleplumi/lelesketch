//! Welcome letter modal: embedded when compiled with `gift-edition` (persisted to `%APPDATA%/lelesketch/gift`),
//! and loaded from that local `gift/` directory in subsequent public builds if present.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use eframe::egui::{self, Color32, CornerRadius, Sense, Stroke, Vec2};
use lelesketch_core::decode_image_bytes;

use crate::shortcuts::app_data_dir;
use crate::theme::{BG_PANEL, BG_PANEL_DARK, BORDER_SUBTLE, TEXT_MUTED, TEXT_PRIMARY};

const LOCK_DURATION_SECS: f32 = 30.0;
const ACCENT_ROSE: Color32 = Color32::from_rgb(225, 118, 156);
const ACCENT_ROSE_BTN: Color32 = Color32::from_rgb(186, 68, 112);

const FILE_PART1: &str = "letter_part1.txt";
const FILE_PART2: &str = "letter_part2.txt";
const FILE_IMG1: &str = "cecienoelle.png";
const FILE_IMG2: &str = "nomesjuntinhos.png";

#[cfg(feature = "gift-edition")]
const EMBEDDED_PART_1: &str = include_str!("../gift/letter_part1.txt");
#[cfg(feature = "gift-edition")]
const EMBEDDED_PART_2: &str = include_str!("../gift/letter_part2.txt");
#[cfg(feature = "gift-edition")]
const EMBEDDED_IMG_1: &[u8] = include_bytes!("../gift/cecienoelle.png");
#[cfg(feature = "gift-edition")]
const EMBEDDED_IMG_2: &[u8] = include_bytes!("../gift/nomesjuntinhos.png");

#[derive(Debug, Clone)]
struct GiftPayload {
    part1: String,
    part2: String,
    img1: Vec<u8>,
    img2: Vec<u8>,
}

impl GiftPayload {
    #[cfg(any(feature = "gift-edition", test))]
    fn save_to_dir(&self, dir: &Path) -> std::io::Result<()> {
        fs::create_dir_all(dir)?;
        fs::write(dir.join(FILE_PART1), &self.part1)?;
        fs::write(dir.join(FILE_PART2), &self.part2)?;
        fs::write(dir.join(FILE_IMG1), &self.img1)?;
        fs::write(dir.join(FILE_IMG2), &self.img2)?;
        Ok(())
    }

    #[cfg(any(not(feature = "gift-edition"), test))]
    fn load_from_dir(dir: &Path) -> Option<Self> {
        let part1 = fs::read_to_string(dir.join(FILE_PART1)).ok()?;
        let part2 = fs::read_to_string(dir.join(FILE_PART2)).ok()?;
        let img1 = fs::read(dir.join(FILE_IMG1)).ok()?;
        let img2 = fs::read(dir.join(FILE_IMG2)).ok()?;
        Some(Self {
            part1,
            part2,
            img1,
            img2,
        })
    }
}

fn local_gift_dir() -> Option<PathBuf> {
    app_data_dir().map(|d| d.join("gift"))
}

pub(crate) struct GiftModalState {
    payload: Option<GiftPayload>,
    pub(crate) open: bool,
    started_at: Option<Instant>,
    locked_wait: bool,
    tex_cecienoelle: Option<egui::TextureHandle>,
    tex_nomesjuntinhos: Option<egui::TextureHandle>,
}

impl GiftModalState {
    pub(crate) fn new(seen_before: bool) -> Self {
        let payload = resolve_payload();
        let should_open = payload.is_some() && !seen_before;
        Self {
            payload,
            open: should_open,
            started_at: should_open.then(Instant::now),
            locked_wait: should_open,
            tex_cecienoelle: None,
            tex_nomesjuntinhos: None,
        }
    }

    pub(crate) fn is_available(&self) -> bool {
        self.payload.is_some()
    }

    pub(crate) fn reopen(&mut self) {
        if self.payload.is_some() {
            self.open = true;
            self.locked_wait = false;
            self.started_at = None;
        }
    }

    fn ensure_textures(&mut self, ctx: &egui::Context) {
        let Some(payload) = &self.payload else {
            return;
        };
        if self.tex_cecienoelle.is_none() {
            self.tex_cecienoelle = load_embedded_texture(ctx, "gift_cecienoelle", &payload.img1);
        }
        if self.tex_nomesjuntinhos.is_none() {
            self.tex_nomesjuntinhos =
                load_embedded_texture(ctx, "gift_nomesjuntinhos", &payload.img2);
        }
    }

    /// Renders the welcome letter modal. Returns `true` when the user confirms and closes it.
    pub(crate) fn render(&mut self, ctx: &egui::Context) -> bool {
        if !self.open || self.payload.is_none() {
            return false;
        }
        self.ensure_textures(ctx);

        let Some(payload) = &self.payload else {
            return false;
        };

        let screen_rect = ctx.content_rect();
        let card_w = (screen_rect.width() - 48.0).clamp(320.0, 560.0);
        let card_h = (screen_rect.height() - 56.0).clamp(300.0, 680.0);

        let (remaining_secs, can_close) = if self.locked_wait {
            let elapsed = self
                .started_at
                .get_or_insert_with(Instant::now)
                .elapsed()
                .as_secs_f32();
            let rem = (LOCK_DURATION_SECS - elapsed).max(0.0);
            if rem > 0.0 {
                ctx.request_repaint_after(Duration::from_millis(100));
            }
            (rem, rem <= 0.0)
        } else {
            (0.0, true)
        };

        // Backdrop stays in Order::Middle so clicking outside can never raise it above the card in Order::Foreground.
        egui::Area::new(egui::Id::NULL.with("gift_letter_backdrop"))
            .order(egui::Order::Middle)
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
                                egui::RichText::new("Para você, Noelle")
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
                                let scroll_h = (card_h - 135.0).max(160.0);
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
                                            egui::RichText::new(&payload.part1)
                                                .size(13.5)
                                                .color(TEXT_PRIMARY),
                                        );

                                        ui.add_space(12.0);
                                        if let Some(tex) = &self.tex_nomesjuntinhos {
                                            paint_centered_image(ui, tex, max_img_w.min(430.0));
                                            ui.add_space(12.0);
                                        }

                                        ui.label(
                                            egui::RichText::new(&payload.part2)
                                                .size(13.5)
                                                .color(TEXT_PRIMARY),
                                        );
                                        ui.add_space(4.0);
                                    });
                            });

                        ui.add_space(12.0);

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
                                        "Li tudo, começar a desenhar".to_owned()
                                    } else {
                                        "Fechar cartinha".to_owned()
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

fn resolve_payload() -> Option<GiftPayload> {
    #[cfg(feature = "gift-edition")]
    {
        let payload = GiftPayload {
            part1: EMBEDDED_PART_1.to_owned(),
            part2: EMBEDDED_PART_2.to_owned(),
            img1: EMBEDDED_IMG_1.to_vec(),
            img2: EMBEDDED_IMG_2.to_vec(),
        };
        if let Some(dir) = local_gift_dir() {
            let _ = payload.save_to_dir(&dir);
        }
        Some(payload)
    }
    #[cfg(not(feature = "gift-edition"))]
    {
        local_gift_dir().and_then(|dir| GiftPayload::load_from_dir(&dir))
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
    fn gift_payload_roundtrips_via_local_dir() {
        let dir = std::env::temp_dir().join(format!("lelesketch_gift_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let original = GiftPayload {
            part1: "hello part 1".to_owned(),
            part2: "hello part 2".to_owned(),
            img1: vec![1, 2, 3],
            img2: vec![4, 5, 6],
        };
        original.save_to_dir(&dir).unwrap();
        let loaded = GiftPayload::load_from_dir(&dir).expect("loads persisted gift");
        assert_eq!(loaded.part1, "hello part 1");
        assert_eq!(loaded.part2, "hello part 2");
        assert_eq!(loaded.img1, vec![1, 2, 3]);
        assert_eq!(loaded.img2, vec![4, 5, 6]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(feature = "gift-edition")]
    #[test]
    fn gift_assets_embed_and_decode() {
        assert!(EMBEDDED_PART_1.starts_with("OOIIII MEU AMOR"));
        assert!(EMBEDDED_PART_2.contains("@leleplumi, sua namorada <3"));
        let img1 = decode_image_bytes(EMBEDDED_IMG_1).expect("cecienoelle image decodes");
        let img2 = decode_image_bytes(EMBEDDED_IMG_2).expect("nomesjuntinhos image decodes");
        assert!(img1.width() > 0 && img1.height() > 0);
        assert!(img2.width() > 0 && img2.height() > 0);
    }
}
