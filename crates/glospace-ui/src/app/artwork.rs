// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
//! Bundled device illustrations, chosen by model and layout. Nothing is fetched.
//! See docs/SOURCE-NOTES.md for how each one was made.
use super::theme::Palette;
use crate::backend::DeviceDescriptor;
use eframe::egui::{self, Color32, ColorImage, TextureHandle, TextureOptions};
use std::sync::{Arc, OnceLock};

/// Grayscale line art: black is ink, white is paper, alpha is the silhouette.
#[derive(Clone, Copy)]
pub(super) struct Artwork {
    id: &'static str,
    png: &'static [u8],
    decoded: &'static OnceLock<Option<Pixels>>,
}

struct Pixels {
    width: usize,
    height: usize,
    /// Premultiplied paper amount and coverage.
    ink: Vec<[f32; 2]>,
}

static GMMK3_PRO_HE_75_ISO: OnceLock<Option<Pixels>> = OnceLock::new();

/// None is normal for a model or layout without its own drawing.
pub(super) fn for_device(device: &DeviceDescriptor) -> Option<Artwork> {
    match (device.vendor_id, device.product_id, device.layout.as_str()) {
        (0x342D, 0xE3F0, "ISO") => Some(Artwork {
            id: "gmmk3-pro-he-75-iso",
            png: include_bytes!("../../assets/gmmk3-pro-he-75-iso.png"),
            decoded: &GMMK3_PRO_HE_75_ISO,
        }),
        _ => None,
    }
}

impl Artwork {
    fn pixels(&self) -> Option<&'static Pixels> {
        self.decoded
            .get_or_init(|| {
                let icon = eframe::icon_data::from_png_bytes(self.png).ok()?;
                Some(Pixels {
                    width: icon.width as usize,
                    height: icon.height as usize,
                    ink: icon
                        .rgba
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .map(|p| {
                            let coverage = f32::from(p[3]) / 255.;
                            [f32::from(p[0]) / 255. * coverage, coverage]
                        })
                        .collect(),
                })
            })
            .as_ref()
    }

    /// Width divided by height.
    pub fn aspect(&self) -> Option<f32> {
        self.pixels().map(|p| p.width as f32 / p.height as f32)
    }

    /// A texture at exactly the requested physical width. Averaging down here keeps
    /// fine hatching even at every window size and display scale.
    pub fn texture(
        &self,
        ctx: &egui::Context,
        width: usize,
        palette: &Palette,
    ) -> Option<TextureHandle> {
        type Cached = Arc<((usize, Color32, Color32), TextureHandle)>;
        let source = self.pixels()?;
        let width = width.clamp(1, source.width);
        let key = (width, palette.paper, palette.ink);
        let slot = egui::Id::new(("artwork", self.id));
        if let Some(cached) = ctx.data(|d| d.get_temp::<Cached>(slot)) {
            if cached.0 == key {
                return Some(cached.1.clone());
            }
        }
        let image = source.scaled(width, palette.paper, palette.ink);
        let texture = ctx.load_texture(self.id, image, TextureOptions::LINEAR);
        ctx.data_mut(|d| d.insert_temp::<Cached>(slot, Arc::new((key, texture.clone()))));
        Some(texture)
    }
}

impl Pixels {
    fn scaled(&self, width: usize, paper: Color32, ink: Color32) -> ColorImage {
        let height = (self.height * width).div_ceil(self.width).max(1);
        // Overlap of each source row or column with one output pixel.
        let spans = |count: usize, from: usize| -> Vec<Vec<(usize, f32)>> {
            let step = from as f32 / count as f32;
            (0..count)
                .map(|i| {
                    let (a, b) = (i as f32 * step, (i + 1) as f32 * step);
                    (a as usize..(b.ceil() as usize).min(from))
                        .map(|s| (s, (b.min(s as f32 + 1.) - a.max(s as f32)).max(0.) / step))
                        .collect()
                })
                .collect()
        };
        let (columns, rows) = (spans(width, self.width), spans(height, self.height));
        let mut pixels = Vec::with_capacity(width * height);
        for row in &rows {
            for column in &columns {
                let mut sum = [0.; 2];
                for &(y, wy) in row {
                    for &(x, wx) in column {
                        let p = self.ink[y * self.width + x];
                        sum[0] += p[0] * wx * wy;
                        sum[1] += p[1] * wx * wy;
                    }
                }
                let [light, coverage] = sum;
                let channel = |paper: u8, ink: u8| {
                    (f32::from(paper) * light + f32::from(ink) * (coverage - light))
                        .round()
                        .clamp(0., 255.) as u8
                };
                pixels.push(Color32::from_rgba_premultiplied(
                    channel(paper.r(), ink.r()),
                    channel(paper.g(), ink.g()),
                    channel(paper.b(), ink.b()),
                    (coverage * 255.).round().clamp(0., 255.) as u8,
                ));
            }
        }
        ColorImage::new([width, height], pixels)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_art_decodes_and_scales_with_a_transparent_edge() {
        let mut device = DeviceDescriptor {
            vendor_id: 0x342D,
            product_id: 0xE3F0,
            layout: "ISO".into(),
            ..crate::app::simulation::descriptor()
        };
        let art = for_device(&device).unwrap();
        assert!(art.aspect().unwrap() > 1.8);
        for width in [90, 241, 880] {
            let image = art
                .pixels()
                .unwrap()
                .scaled(width, Color32::WHITE, Color32::BLACK);
            assert_eq!(image.width(), width);
            assert_eq!(image.pixels[0], Color32::TRANSPARENT);
            // Both tones survive reduction to the narrowest card.
            assert!(image.pixels.iter().any(|p| p.a() == 255 && p.r() > 200));
            assert!(image.pixels.iter().any(|p| p.a() == 255 && p.r() < 60));
        }
        device.layout = "ANSI".into();
        assert!(for_device(&device).is_none());
        device.layout = "ISO".into();
        device.product_id = 1;
        assert!(for_device(&device).is_none());
    }
}
