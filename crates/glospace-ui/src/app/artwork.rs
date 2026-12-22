// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
//! Bundled device illustrations, chosen by model and layout. Nothing is fetched.
//! See docs/SOURCE-NOTES.md for how each one was made.
use crate::backend::DeviceDescriptor;
use eframe::egui::{self, Color32, ColorImage, TextureHandle, TextureOptions};
use std::sync::{Arc, OnceLock};

/// Shaded grayscale art with a transparent background. Free brushwork needs dark
/// ink on a light card and pale ink on a dark one, so each theme has a picture.
#[derive(Clone, Copy)]
pub(super) struct Artwork {
    id: &'static str,
    light: &'static Picture,
    dark: &'static Picture,
}

struct Picture {
    png: &'static [u8],
    decoded: OnceLock<Option<Pixels>>,
}

struct Pixels {
    width: usize,
    height: usize,
    /// Premultiplied tone and coverage.
    tones: Vec<[f32; 2]>,
}

impl Picture {
    const fn new(png: &'static [u8]) -> Self {
        Self {
            png,
            decoded: OnceLock::new(),
        }
    }
}

static BLOOM_LIGHT: Picture =
    Picture::new(include_bytes!("../../assets/gmmk3-pro-he-75-iso-light.png"));
static BLOOM_DARK: Picture =
    Picture::new(include_bytes!("../../assets/gmmk3-pro-he-75-iso-dark.png"));

/// None is normal for a model or layout without its own drawing.
pub(super) fn for_device(device: &DeviceDescriptor) -> Option<Artwork> {
    match (device.vendor_id, device.product_id, device.layout.as_str()) {
        (0x342D, 0xE3F0, "ISO") => Some(Artwork {
            id: "gmmk3-pro-he-75-iso",
            light: &BLOOM_LIGHT,
            dark: &BLOOM_DARK,
        }),
        _ => None,
    }
}

impl Picture {
    fn pixels(&self) -> Option<&Pixels> {
        self.decoded
            .get_or_init(|| {
                let icon = eframe::icon_data::from_png_bytes(self.png).ok()?;
                Some(Pixels {
                    width: icon.width as usize,
                    height: icon.height as usize,
                    tones: icon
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
}

impl Artwork {
    fn pixels(&self, dark: bool) -> Option<&'static Pixels> {
        if dark { self.dark } else { self.light }.pixels()
    }

    /// Width divided by height.
    pub fn aspect(&self, dark: bool) -> Option<f32> {
        self.pixels(dark).map(|p| p.width as f32 / p.height as f32)
    }

    /// A texture at exactly the requested physical width. Averaging down here keeps
    /// fine lines even at every window size and display scale.
    pub fn texture(&self, ctx: &egui::Context, width: usize, dark: bool) -> Option<TextureHandle> {
        type Cached = Arc<((usize, bool), TextureHandle)>;
        let source = self.pixels(dark)?;
        let key = (width.clamp(1, source.width), dark);
        let slot = egui::Id::new(("artwork", self.id));
        if let Some(cached) = ctx.data(|d| d.get_temp::<Cached>(slot)) {
            if cached.0 == key {
                return Some(cached.1.clone());
            }
        }
        let texture = ctx.load_texture(self.id, source.scaled(key.0), TextureOptions::LINEAR);
        ctx.data_mut(|d| d.insert_temp::<Cached>(slot, Arc::new((key, texture.clone()))));
        Some(texture)
    }
}

impl Pixels {
    fn scaled(&self, width: usize) -> ColorImage {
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
                        let p = self.tones[y * self.width + x];
                        sum[0] += p[0] * wx * wy;
                        sum[1] += p[1] * wx * wy;
                    }
                }
                let [tone, alpha] = sum.map(|v| (v * 255.).round().clamp(0., 255.) as u8);
                pixels.push(Color32::from_rgba_premultiplied(tone, tone, tone, alpha));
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
        assert_eq!(art.aspect(true), art.aspect(false));
        for dark in [false, true] {
            assert!(art.aspect(dark).unwrap() > 1.6);
            for width in [90, 219, 960] {
                let image = art.pixels(dark).unwrap().scaled(width);
                assert_eq!(image.width(), width);
                let (w, h) = (image.width(), image.height());
                // No paper: each corner shows the card through it.
                for corner in [0, w - 1, w * (h - 1), w * h - 1] {
                    assert!(image.pixels[corner].a() < 40, "{dark} {width}");
                }
                // Black and white only, and both ends survive the narrowest card.
                assert!(image
                    .pixels
                    .iter()
                    .all(|p| p.r() == p.g() && p.g() == p.b()));
                assert!(image.pixels.iter().any(|p| p.a() == 255 && p.r() > 200));
                assert!(image.pixels.iter().any(|p| p.a() == 255 && p.r() < 40));
            }
        }
        device.layout = "ANSI".into();
        assert!(for_device(&device).is_none());
        device.layout = "ISO".into();
        device.product_id = 1;
        assert!(for_device(&device).is_none());
    }
}
