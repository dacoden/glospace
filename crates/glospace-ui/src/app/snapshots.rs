// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
//! Offscreen pictures of the real workspace, for review and documentation.
//! Fixture inventory and settings only: no window, device, service or saved file.
//!
//!     SNAPSHOT_DIR=/some/folder cargo test -p glospace-ui snapshots -- --ignored
//!
//! SNAPSHOT_ONLY keeps scenes whose name contains its text. Set SNAPSHOT_FRAMES to also write the frames of the Rainbow animation.
use super::{state::Page, GloSpaceApp};
use crate::model::{AppConfig, KeyboardLayout, Theme};
use eframe::egui::{self, epaint, pos2, vec2, ColorImage, Rect};
use glospace_core::{
    macros::{Event, MacroId, Sequence},
    mapping::Action,
    presets::{Preset, PresetKind, PresetLighting},
};
use std::{collections::HashMap, io::Write, path::Path};

struct Scene {
    name: &'static str,
    page: Page,
    /// Visible text to press, in order.
    clicks: &'static [&'static str],
    size: (usize, usize),
    scale: f32,
    theme: Theme,
    edited: bool,
    devices: usize,
    effect: Option<PresetLighting>,
}

const fn scene(name: &'static str, page: Page, size: (usize, usize)) -> Scene {
    Scene {
        name,
        page,
        clicks: &[],
        size,
        scale: 1.,
        theme: Theme::Dark,
        edited: false,
        devices: 1,
        effect: None,
    }
}

fn color(rgb: [u8; 3], brightness: u8) -> glospace_core::presets::Color {
    glospace_core::presets::Color { rgb, brightness }
}

fn scenes() -> Vec<Scene> {
    use Page::*;
    vec![
        scene("overview", Overview, (1080, 446)),
        scene("lighting", Lighting, (1080, 826)),
        Scene {
            clicks: &["W"],
            ..scene("performance", Performance, (1080, 864))
        },
        Scene {
            clicks: &["F12"],
            ..scene("mapping", Mapping, (1080, 1250))
        },
        Scene {
            clicks: &["F12", "Mod Tap"],
            ..scene("advanced", Mapping, (1080, 920))
        },
        scene("macros", Macros, (1080, 552)),
        // Review only. These do not replace a documentation image.
        Scene {
            edited: true,
            ..scene("review-lighting-unsaved", Lighting, (1080, 826))
        },
        Scene {
            edited: true,
            ..scene("review-lighting-narrow", Lighting, (560, 510))
        },
        Scene {
            devices: 2,
            ..scene("review-overview-two", Overview, (1080, 446))
        },
        Scene {
            devices: 3,
            ..scene("review-overview-three", Overview, (1080, 600))
        },
        Scene {
            devices: 4,
            ..scene("review-overview-four", Overview, (1080, 600))
        },
        Scene {
            devices: 4,
            theme: Theme::Light,
            ..scene("review-overview-four-light", Overview, (1080, 600))
        },
        Scene {
            devices: 3,
            ..scene("review-overview-three-narrow", Overview, (560, 800))
        },
        Scene {
            devices: 4,
            ..scene("review-overview-four-breakpoint", Overview, (930, 600))
        },
        Scene {
            devices: 3,
            scale: 1.5,
            ..scene("review-overview-three-scaled", Overview, (1080, 600))
        },
        Scene {
            clicks: &["W"],
            theme: Theme::Light,
            ..scene("review-performance-light", Performance, (1080, 864))
        },
        Scene {
            theme: Theme::Light,
            ..scene("review-overview-narrow-light", Overview, (560, 510))
        },
        scene("review-overview-narrow", Overview, (560, 510)),
        scene("review-overview-wide", Overview, (1920, 700)),
        Scene {
            theme: Theme::Light,
            ..scene("review-overview-light", Overview, (1080, 446))
        },
        Scene {
            theme: Theme::Light,
            edited: true,
            ..scene("review-lighting-light", Lighting, (1080, 826))
        },
        Scene {
            scale: 1.5,
            ..scene("review-overview-scaled", Overview, (820, 446))
        },
        Scene {
            scale: 2.,
            edited: true,
            ..scene("review-lighting-scaled", Lighting, (820, 700))
        },
        Scene {
            effect: Some(PresetLighting::Solid {
                color: color([0, 0, 255], 95),
            }),
            ..scene("review-legends-blue", Lighting, (820, 660))
        },
        Scene {
            effect: Some(PresetLighting::Pingpong {
                color: color([255, 0, 40], 95),
                speed: 50,
            }),
            ..scene("review-legends-pingpong", Lighting, (820, 660))
        },
        Scene {
            effect: Some(PresetLighting::LinkedBreathing {
                color: color([120, 0, 255], 95),
                speed: 50,
            }),
            ..scene("review-legends-breathing", Lighting, (820, 660))
        },
        // The notice opens only where the build may apply a shared Solid.
        Scene {
            clicks: &["Apply"],
            effect: Some(PresetLighting::Zones {
                keybed: Some(color([0, 255, 0], 40)),
                side: None,
            }),
            ..scene("review-solid-notice", Lighting, (1080, 826))
        },
        scene("review-paused-banner", Lighting, (1080, 826)),
        Scene {
            clicks: &["Recover"],
            ..scene("review-paused-recover", Overview, (560, 510))
        },
    ]
}

fn fixture(scene: &Scene) -> GloSpaceApp {
    let mut config = AppConfig::default();
    let mut devices = Vec::new();
    for i in 0..scene.devices {
        let mut device = super::simulation::descriptor();
        if i > 0 {
            device.id = format!("fixture-{i}");
            device.path = format!("fixture://art-{i}");
        }
        if i == 2 {
            device.name = "Keyboard without an illustration".into();
            device.product_id = 1;
        }
        config.ensure_device(&device.id, KeyboardLayout::Iso);
        devices.push(device);
    }
    let mut spectrum = Preset::empty("Spectrum", KeyboardLayout::Iso);
    spectrum.kind = PresetKind::Lighting;
    spectrum.lighting = Some(scene.effect.clone().unwrap_or(PresetLighting::Rainbow {
        brightness: 85,
        speed: 45,
    }));
    config.insert_preset("spectrum", spectrum).unwrap();
    config
        .save_macro(
            MacroId::fresh(),
            Sequence {
                name: "Double jump".into(),
                events: [(true, 60), (false, 150), (true, 60), (false, 20)]
                    .map(|(press, delay_ms)| Event {
                        input: Action::decode([0, 0, 44, 0]),
                        press,
                        delay_ms,
                    })
                    .to_vec(),
            },
            None,
        )
        .unwrap();
    config.preferences.theme = scene.theme;
    // Never written: no scene saves, and the folder does not exist.
    let path = Path::new("fixture-only/profiles.json").to_path_buf();
    let mut app = GloSpaceApp::from_config(config, path, String::new(), true);
    app.devices = devices;
    app.selected_device_id = Some("fixture".into());
    app.sync_editors();
    app.observe_hardware("fixture", (0, 0), true);
    app.open_for_snapshot(scene.edited);
    app.page = scene.page;
    app.solid_notice_accepted = false;
    if scene.name.starts_with("review-paused") {
        app.stop = Some(glospace_core::Stop {
            reason: "The keyboard did not confirm the end of a color change.",
            recoverable: true,
        });
    }
    app
}

/// Just enough of a rasterizer for egui meshes: bilinear samples, premultiplied blend.
struct Canvas {
    size: [usize; 2],
    rgb: Vec<[f32; 3]>,
}

impl Canvas {
    fn mesh(&mut self, mesh: &epaint::Mesh, texture: &ColorImage, clip: Rect, scale: f32) {
        let sample = |x: i32, y: i32| {
            texture[(
                x.clamp(0, texture.width() as i32 - 1) as usize,
                y.clamp(0, texture.height() as i32 - 1) as usize,
            )]
        };
        let cross = |a: egui::Vec2, b: egui::Vec2| a.x * b.y - a.y * b.x;
        let clip = Rect::from_min_max(
            (clip.min.to_vec2() * scale).round().to_pos2(),
            (clip.max.to_vec2() * scale).round().to_pos2(),
        );
        for triangle in mesh.indices.as_chunks::<3>().0 {
            let [a, b, c] = [0, 1, 2].map(|i| mesh.vertices[triangle[i] as usize]);
            let [pa, pb, pc] = [a, b, c].map(|v| (v.pos.to_vec2() * scale).to_pos2());
            let area = cross(pb - pa, pc - pa);
            if area.abs() < 1e-6 {
                continue;
            }
            let low = pa.min(pb).min(pc).max(clip.min).max(pos2(0., 0.));
            let high = pa.max(pb).max(pc).min(clip.max);
            for y in low.y as usize..(high.y.ceil().max(0.) as usize).min(self.size[1]) {
                for x in low.x as usize..(high.x.ceil().max(0.) as usize).min(self.size[0]) {
                    let p = pos2(x as f32 + 0.5, y as f32 + 0.5);
                    if !clip.contains(p) {
                        continue;
                    }
                    let u = cross(pb - p, pc - p) / area;
                    let v = cross(pc - p, pa - p) / area;
                    let w = 1. - u - v;
                    // Half-open edges keep shared borders from blending twice.
                    if u < 0. || v < 0. || w <= 0. {
                        continue;
                    }
                    let uv = a.uv.to_vec2() * u + b.uv.to_vec2() * v + c.uv.to_vec2() * w;
                    let t =
                        uv * vec2(texture.width() as f32, texture.height() as f32) - vec2(0.5, 0.5);
                    let (ix, iy) = (t.x.floor() as i32, t.y.floor() as i32);
                    let (fx, fy) = (t.x - ix as f32, t.y - iy as f32);
                    let texels = [(0, 0), (1, 0), (0, 1), (1, 1)]
                        .map(|(dx, dy)| sample(ix + dx, iy + dy).to_array());
                    let source = std::array::from_fn::<f32, 4, _>(|k| {
                        let mix = |i: usize, j: usize| {
                            f32::from(texels[i][k]) * (1. - fx) + f32::from(texels[j][k]) * fx
                        };
                        let tint = |v: &epaint::Vertex| f32::from(v.color.to_array()[k]);
                        (mix(0, 1) * (1. - fy) + mix(2, 3) * fy)
                            * (tint(&a) * u + tint(&b) * v + tint(&c) * w)
                            / 255.
                    });
                    let pixel = &mut self.rgb[y * self.size[0] + x];
                    for k in 0..3 {
                        pixel[k] = source[k] + pixel[k] * (1. - source[3] / 255.);
                    }
                }
            }
        }
    }

    fn write(&self, path: &Path) {
        let mut file = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
        write!(file, "P6\n{} {}\n255\n", self.size[0], self.size[1]).unwrap();
        for pixel in &self.rgb {
            file.write_all(&pixel.map(|v| v.round().clamp(0., 255.) as u8))
                .unwrap();
        }
    }
}

fn apply_textures(
    textures: &mut HashMap<egui::TextureId, ColorImage>,
    delta: epaint::textures::TexturesDelta,
) {
    let mut delta = delta;
    for (id, changes) in delta.set.drain() {
        for change in changes {
            let epaint::ImageData::Color(image) = change.image;
            let Some([x, y]) = change.pos else {
                textures.insert(id, (*image).clone());
                continue;
            };
            let target = textures.get_mut(&id).unwrap();
            for row in 0..image.height() {
                let start = (y + row) * target.width() + x;
                target.pixels[start..start + image.width()]
                    .copy_from_slice(&image.pixels[row * image.width()..(row + 1) * image.width()]);
            }
        }
    }
    delta.clear();
}

fn paint(
    primitives: Vec<epaint::ClippedPrimitive>,
    textures: &HashMap<egui::TextureId, ColorImage>,
    size: [usize; 2],
    clear: [u8; 4],
    scale: f32,
    path: &Path,
) {
    let mut canvas = Canvas {
        size,
        rgb: vec![[0, 1, 2].map(|i| f32::from(clear[i])); size[0] * size[1]],
    };
    for clipped in primitives {
        let epaint::Primitive::Mesh(mesh) = clipped.primitive else {
            panic!("paint callbacks are not used");
        };
        canvas.mesh(&mesh, &textures[&mesh.texture_id], clipped.clip_rect, scale);
    }
    canvas.write(path);
}

fn render(scene: &Scene, folder: &Path) {
    let mut app = fixture(scene);
    let ctx = egui::Context::default();
    let mut textures = HashMap::new();
    let mut drawing: Vec<std::thread::JoinHandle<()>> = Vec::new();
    let mut labels: HashMap<String, egui::Pos2> = HashMap::new();
    let logical = vec2(scene.size.0 as f32, scene.size.1 as f32);
    let first = 8 + scene.clicks.len() * 5;
    let animated = scene.name == "lighting" && std::env::var_os("SNAPSHOT_FRAMES").is_some();
    for n in 0..first + if animated { 25 } else { 1 } {
        let step = n.saturating_sub(3);
        let events = match scene.clicks.get(step / 5) {
            Some(label) if n >= 3 && step % 5 < 2 => {
                let at = *labels
                    .get(*label)
                    .unwrap_or_else(|| panic!("{}: {label} is not visible", scene.name));
                super::render::press(at, step % 5 == 0)
            }
            _ => vec![egui::Event::PointerGone],
        };
        let mut input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0., 0.), logical)),
            events,
            time: Some(n as f64 / 12.),
            ..Default::default()
        };
        input
            .viewports
            .get_mut(&egui::ViewportId::ROOT)
            .unwrap()
            .native_pixels_per_point = Some(scene.scale);
        let mut output = ctx.run_ui(input, |ui| app.workspace(ui));
        assert!(app.receiver.is_none(), "a snapshot must never start a job");
        labels.clear();
        for shape in &output.shapes {
            if let egui::Shape::Text(text) = &shape.shape {
                labels.insert(
                    text.galley.text().to_owned(),
                    text.pos + text.galley.size() * 0.5,
                );
            }
        }
        apply_textures(&mut textures, std::mem::take(&mut output.textures_delta));
        if n < first {
            continue;
        }
        let size = [logical.x, logical.y].map(|v| (v * scene.scale).round() as usize);
        // Start from the window color, or feathered edges blend with black.
        let clear = ctx.global_style().visuals.panel_fill.to_array();
        let primitives = ctx.tessellate(output.shapes, output.pixels_per_point);
        let name = if animated {
            format!("{}-{:02}.ppm", scene.name, n - first)
        } else {
            format!("{}.ppm", scene.name)
        };
        let (path, textures, scale) = (folder.join(name), textures.clone(), scene.scale);
        // Frames are independent once tessellated. Draw a few at a time.
        if drawing.len() == 6 {
            drawing.remove(0).join().unwrap();
        }
        drawing.push(std::thread::spawn(move || {
            paint(primitives, &textures, size, clear, scale, &path);
        }));
    }
    for frame in drawing {
        frame.join().unwrap();
    }
}

#[test]
#[ignore = "writes review images to SNAPSHOT_DIR"]
fn write_snapshots() {
    let folder = std::env::var_os("SNAPSHOT_DIR").expect("set SNAPSHOT_DIR to an existing folder");
    let only = std::env::var("SNAPSHOT_ONLY").unwrap_or_default();
    let scenes: Vec<_> = scenes()
        .into_iter()
        .filter(|s| s.name.contains(&only))
        .collect();
    // A few at a time: each scene is independent and holds its own context.
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|threads| {
        for _ in 0..6 {
            threads.spawn(|| {
                while let Some(scene) =
                    scenes.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
                {
                    render(scene, Path::new(&folder));
                }
            });
        }
    });
}
