// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
use crate::app::{brightness, theme};
mod composition;
mod live;
mod mapping;
mod motion;
mod palette;
use eframe::egui;
use glospace_core::presets::{
    preset_plan, BreathingPreview, Color, KeyOverride, PaletteEffect, PatternEffect, Preset,
    PresetKind, PresetLighting, PresetPlan, ReactiveEffect, WaveEffect,
};

fn rgb(ui: &mut egui::Ui, value: &mut [u8; 3]) -> bool {
    ui.horizontal(|ui| {
        let mut changed = ui.color_edit_button_srgb(value).changed();
        let id = ui.next_auto_id().with("hex");
        let mut text = ui
            .data(|d| d.get_temp::<([u8; 3], String)>(id))
            .filter(|(color, _)| color == value)
            .map(|(_, s)| s)
            .unwrap_or_else(|| format!("#{:02X}{:02X}{:02X}", value[0], value[1], value[2]));
        ui.add(
            egui::TextEdit::singleline(&mut text)
                .desired_width(86.)
                .char_limit(7),
        );
        let digits = text.trim().trim_start_matches('#');
        if digits.len() == 6 && digits.bytes().all(|c| c.is_ascii_hexdigit()) {
            let [_, r, g, b] = u32::from_str_radix(digits, 16).unwrap().to_be_bytes();
            changed |= *value != [r, g, b];
            *value = [r, g, b];
        } else {
            ui.colored_label(ui.visuals().error_fg_color, "#RRGGBB");
            ui.data_mut(|d| d.insert_temp(egui::Id::new("incomplete-color"), true));
        }
        ui.data_mut(|d| d.insert_temp(id, (*value, text)));
        changed
    })
    .inner
}

fn base_color(ui: &mut egui::Ui, color: &mut Color) {
    rgb(ui, &mut color.rgb);
    brightness::base(ui, &mut color.brightness);
}

// Individual key colors are scaled to RGB bytes before encoding. Every percent
// is a distinct request, unlike the stepped base level.
fn color(ui: &mut egui::Ui, color: &mut Color) {
    rgb(ui, &mut color.rgb);
    theme::slider(
        ui,
        egui::Slider::new(&mut color.brightness, 0..=100).text("Brightness %"),
    );
}

#[cfg(test)]
pub(super) fn settings(ui: &mut egui::Ui, preset: &mut Preset) {
    editor(ui, preset, None, Default::default(), &Default::default());
}
pub(super) fn editor(
    ui: &mut egui::Ui,
    preset: &mut Preset,
    device: Option<&crate::model::DeviceSettings>,
    rate: crate::app::views::performance::Rate,
    macros: &glospace_core::macros::Library,
) {
    if preset.kind == PresetKind::Mapping {
        return mapping::editor(ui, preset, macros);
    }
    if preset.kind == PresetKind::Performance {
        crate::app::views::performance::preset(ui, preset, device, rate);
        return;
    }
    let default_color = Color {
        rgb: [0, 203, 255],
        brightness: 40,
    };
    composition::selector(ui, preset, &default_color, device);
    live::board(ui, preset);
    lighting_controls(ui, preset, default_color);
}

pub(super) fn single_color(
    scope: &PresetLighting,
    default_color: &Color,
    previous_speed: u8,
) -> Option<(Color, u8)> {
    // Offer conversion only for a single color so independent side drafts survive.
    match scope {
        PresetLighting::Zones {
            keybed: Some(color),
            side: None,
        } => Some((color.clone(), previous_speed)),
        PresetLighting::Solid { color } => Some((color.clone(), 50)),
        PresetLighting::Off {} => Some((default_color.clone(), previous_speed)),
        PresetLighting::GloriousMode { brightness, speed }
        | PresetLighting::AcidMode { brightness, speed }
        | PresetLighting::Rainbow { brightness, speed }
        | PresetLighting::HeartbeatSensor { brightness, speed } => Some((
            Color {
                brightness: *brightness,
                ..default_color.clone()
            },
            *speed,
        )),
        PresetLighting::Surmount { color, speed }
        | PresetLighting::LinkedBreathing { color, speed }
        | PresetLighting::SpiralingWave { color, speed }
        | PresetLighting::Matrix2 { color, speed }
        | PresetLighting::Matrix3 { color, speed }
        | PresetLighting::FastRunWithoutTrace { color, speed }
        | PresetLighting::DigitalTimes { color, speed }
        | PresetLighting::Kamehemeha { color, speed }
        | PresetLighting::Pingpong { color, speed }
        | PresetLighting::Wave1 { color, speed }
        | PresetLighting::Wave2 { color, speed }
        | PresetLighting::RippleGraff { color, speed }
        | PresetLighting::PassWithoutTrace { color, speed } => Some((color.clone(), *speed)),
        _ => None,
    }
}
pub(super) fn options_for(color: Color, speed: u8) -> [(&'static str, PresetLighting); 19] {
    let brightness = color.brightness;
    let rate = speed.max(1);
    [
        (
            "Solid",
            PresetLighting::Zones {
                keybed: Some(color.clone()),
                side: None,
            },
        ),
        ("Off", PresetLighting::Off {}),
        (
            PaletteEffect::GloriousMode.label(),
            PresetLighting::GloriousMode {
                brightness,
                speed: rate,
            },
        ),
        (
            PaletteEffect::AcidMode.label(),
            PresetLighting::AcidMode {
                brightness,
                speed: rate,
            },
        ),
        (
            PaletteEffect::Rainbow.label(),
            PresetLighting::Rainbow {
                brightness,
                speed: rate,
            },
        ),
        (
            PaletteEffect::HeartbeatSensor.label(),
            PresetLighting::HeartbeatSensor {
                brightness,
                speed: rate,
            },
        ),
        (
            PatternEffect::Surmount.label(),
            PresetLighting::Surmount {
                color: color.clone(),
                speed: rate,
            },
        ),
        (
            "Linked Breathing",
            PresetLighting::LinkedBreathing {
                color: color.clone(),
                speed,
            },
        ),
        (
            "Wave #1",
            PresetLighting::Wave1 {
                color: color.clone(),
                speed,
            },
        ),
        (
            "Wave #2",
            PresetLighting::Wave2 {
                color: color.clone(),
                speed,
            },
        ),
        (
            "Spiraling Wave",
            PresetLighting::SpiralingWave {
                color: color.clone(),
                speed,
            },
        ),
        (
            "Matrix 2",
            PresetLighting::Matrix2 {
                color: color.clone(),
                speed,
            },
        ),
        (
            "Matrix 3",
            PresetLighting::Matrix3 {
                color: color.clone(),
                speed,
            },
        ),
        (
            PatternEffect::FastRunWithoutTrace.label(),
            PresetLighting::FastRunWithoutTrace {
                color: color.clone(),
                speed,
            },
        ),
        (
            PatternEffect::DigitalTimes.label(),
            PresetLighting::DigitalTimes {
                color: color.clone(),
                speed,
            },
        ),
        (
            PatternEffect::Kamehemeha.label(),
            PresetLighting::Kamehemeha {
                color: color.clone(),
                speed,
            },
        ),
        (
            PatternEffect::Pingpong.label(),
            PresetLighting::Pingpong {
                color: color.clone(),
                speed,
            },
        ),
        (
            "Ripple Graff",
            PresetLighting::RippleGraff {
                color: color.clone(),
                speed,
            },
        ),
        (
            "Pass Without Trace",
            PresetLighting::PassWithoutTrace { color, speed },
        ),
    ]
}
fn lighting_controls(ui: &mut egui::Ui, preset: &mut Preset, default_color: Color) {
    if let Some(scope) = &mut preset.lighting {
        let memory = ui.make_persistent_id("last-rgb");
        let previous = ui.data(|d| d.get_temp::<(Color, u8)>(memory));
        let fallback = previous.as_ref().map_or(&default_color, |(c, _)| c);
        let paired = memory.with("saved-solid");
        if let PresetLighting::Zones { side: Some(_), .. } = scope {
            ui.data_mut(|d| d.insert_temp(paired, scope.clone()));
        }
        let source = single_color(scope, fallback, previous.as_ref().map_or(50, |(_, s)| *s))
            .or_else(|| match scope {
                PresetLighting::Zones { keybed, side } => {
                    keybed.clone().or_else(|| side.clone()).map(|c| (c, 50))
                }
                _ => None,
            });
        let selector =
            |ui: &mut egui::Ui, scope: &mut PresetLighting, (color, speed): (Color, u8)| {
                ui.data_mut(|d| d.insert_temp(memory, (color.clone(), speed)));
                let clear = PresetLighting::Solid {
                    color: color.clone(),
                };
                let options = options_for(color, speed);
                let current = options.iter().find(|(_, value)| value == scope).map_or(
                    if *scope == clear {
                        "Solid + clear overrides"
                    } else {
                        "Saved solid zones"
                    },
                    |(label, _)| *label,
                );
                egui::ComboBox::from_id_salt("shared-effects")
                    .selected_text(current)
                    .width(206.)
                    .show_ui(ui, |ui| {
                        for (name, option) in options {
                            ui.selectable_value(scope, option, name);
                        }
                        ui.selectable_value(scope, clear, "Solid + clear overrides");
                        if let Some(zones) = ui.data(|d| d.get_temp::<PresetLighting>(paired)) {
                            ui.selectable_value(scope, zones, "Saved solid zones");
                        }
                    });
            };
        // Choose the effect before rendering its controls in the same frame.
        let settings = |ui: &mut egui::Ui, scope: &mut PresetLighting| {
            ui.push_id("lighting", |ui| match scope {
                PresetLighting::Off {} => {}
                PresetLighting::GloriousMode { brightness, speed }
                | PresetLighting::AcidMode { brightness, speed }
                | PresetLighting::Rainbow { brightness, speed }
                | PresetLighting::HeartbeatSensor { brightness, speed } => {
                    brightness::base(ui, brightness);
                    ui.add(egui::Slider::new(speed, 1..=100).text("Speed %"));
                }
                PresetLighting::Surmount {
                    color: choice,
                    speed,
                } => {
                    base_color(ui, choice);
                    ui.add(egui::Slider::new(speed, 1..=100).text("Speed %"));
                }
                PresetLighting::LinkedBreathing {
                    color: choice,
                    speed,
                }
                | PresetLighting::RippleGraff {
                    color: choice,
                    speed,
                }
                | PresetLighting::PassWithoutTrace {
                    color: choice,
                    speed,
                }
                | PresetLighting::SpiralingWave {
                    color: choice,
                    speed,
                }
                | PresetLighting::Matrix2 {
                    color: choice,
                    speed,
                }
                | PresetLighting::Matrix3 {
                    color: choice,
                    speed,
                }
                | PresetLighting::Wave1 {
                    color: choice,
                    speed,
                }
                | PresetLighting::Wave2 {
                    color: choice,
                    speed,
                }
                | PresetLighting::FastRunWithoutTrace {
                    color: choice,
                    speed,
                }
                | PresetLighting::DigitalTimes {
                    color: choice,
                    speed,
                }
                | PresetLighting::Kamehemeha {
                    color: choice,
                    speed,
                }
                | PresetLighting::Pingpong {
                    color: choice,
                    speed,
                } => {
                    base_color(ui, choice);
                    ui.add(egui::Slider::new(speed, 0..=100).text("Speed %"));
                }
                PresetLighting::Zones { keybed, side } => {
                    ui.collapsing("Solid options", |ui| {
                        let mut target = match (keybed.is_some(), side.is_some()) {
                            (true, true) => 2,
                            (false, true) => 1,
                            _ => 0,
                        };
                        let previous = target;
                        ui.horizontal_wrapped(|ui| {
                            for (value, label) in
                                [(0, "Shared"), (1, "Side only"), (2, "Shared + side")]
                            {
                                ui.selectable_value(&mut target, value, label);
                            }
                        });
                        if target != previous {
                            if target == 1 {
                                *keybed = None;
                            } else {
                                keybed.get_or_insert(default_color.clone());
                            }
                            if target == 0 {
                                *side = None;
                            } else {
                                side.get_or_insert(default_color.clone());
                            }
                        }
                    });
                    if let Some(choice) = keybed {
                        ui.push_id("Keybed", |ui| {
                            ui.label("Shared color");
                            base_color(ui, choice);
                        });
                    }
                    if let Some(choice) = side {
                        ui.push_id("Side LEDs", |ui| {
                            ui.label("Side LEDs");
                            rgb(ui, &mut choice.rgb);
                            brightness::side(ui, &mut choice.brightness);
                        });
                    }
                }
                PresetLighting::Solid { color: choice } => {
                    base_color(ui, choice);
                }
                PresetLighting::StaticComposition {
                    keybed,
                    outer,
                    outer_breathing_speed,
                    outer_palette,
                    outer_effect,
                    ..
                } => {
                    crate::app::views::paired(
                        ui,
                        |ui| {
                            ui.strong("Keybed default");
                            ui.push_id("default-key", |ui| color(ui, keybed));
                        },
                        |ui| {
                            ui.strong("Outer lighting · both strips");
                            composition::outer_controls(
                                ui,
                                outer,
                                outer_breathing_speed,
                                outer_palette,
                                outer_effect,
                            );
                        },
                    );
                }
                PresetLighting::PerKey { .. } => {}
            });
        };
        if let Some(source) = source {
            if ui.available_width() >= 610. {
                ui.columns(2, |cols| {
                    selector(&mut cols[0], scope, source);
                    settings(&mut cols[1], scope);
                });
            } else {
                selector(ui, scope, source);
                settings(ui, scope);
            }
        } else {
            settings(ui, scope);
        }
    }
}

// Sample the three translating linear gradients in CORE's 750 × 372 ISO canvas.
// Position is normalized; travel is in canvas pixels. Timing is illustrative.
#[derive(Clone, Copy)]
enum BandStyle {
    Wave1,
    Spiraling,
}

fn band_intensity(style: BandStyle, pos: egui::Vec2, travel: f32, brightness: f32) -> f32 {
    let pos = if matches!(style, BandStyle::Spiraling) && pos.y >= 0.5 {
        egui::vec2(1.0 - pos.x, pos.y - 0.5)
    } else {
        pos
    };
    let (origins, reset, period, start, axis, low, peak, end) = match style {
        BandStyle::Wave1 => (
            [100., 650., -450.],
            -450.,
            1600.,
            egui::vec2(-400., 372.),
            egui::vec2(1200., -372.),
            0.,
            0.22,
            0.44,
        ),
        BandStyle::Spiraling => (
            [100., 650., -450.],
            -450.,
            1600.,
            egui::vec2(-400., 372.),
            egui::vec2(1200., -372.),
            0.30,
            0.50,
            0.80,
        ),
    };
    let point = egui::vec2(pos.x * 750., pos.y * 372.) - start;
    let mut intensity = 0.;
    for origin in origins {
        let offset = reset + (origin - reset + travel).rem_euclid(period);
        let t = (point - egui::vec2(offset, 0.)).dot(axis) / axis.length_sq();
        let band = ((t - low) / (peak - low))
            .min((end - t) / (end - peak))
            .clamp(0., 1.);
        intensity += (1. - intensity) * band * brightness;
    }
    intensity
}

fn spot_batch(birth: u64, min_count: usize, mut draw: impl FnMut(f32, f32)) {
    let mut state = (birth as u32).wrapping_mul(2654435761);
    let mut random = || {
        state = state.wrapping_mul(1664525).wrapping_add(1013904223);
        (state >> 8) as f32 / 16777216.
    };
    let count = min_count + (random() * 6.) as usize;
    for _ in 0..count {
        draw(random(), random());
    }
}

#[cfg(test)]
mod wave_tests {
    use super::*;

    #[test]
    fn spiraling_lower_half_mirrors_the_upper_bands() {
        for travel in [0., 100., 400.] {
            assert!(
                (band_intensity(BandStyle::Spiraling, egui::vec2(0.25, 0.2), travel, 1.)
                    - band_intensity(BandStyle::Spiraling, egui::vec2(0.75, 0.7), travel, 1.))
                .abs()
                    < 0.0001
            );
        }
    }
    #[test]
    fn wave1_crest_moves_right_and_wraps() {
        let at = |x: f32, travel, brightness| {
            band_intensity(
                BandStyle::Wave1,
                egui::vec2(x / 750., 290.16 / 372.),
                travel,
                brightness,
            )
        };
        assert!((at(514., 0., 1.) - 1.).abs() < 0.001);
        assert!((at(589., 75., 0.5) - 0.5).abs() < 0.001);
        assert!(at(514., 75., 1.) < 0.9);
        assert_eq!(at(514., 1600., 1.), at(514., 0., 1.));
        assert_eq!(at(514., 0., 0.), 0.);
    }
}
