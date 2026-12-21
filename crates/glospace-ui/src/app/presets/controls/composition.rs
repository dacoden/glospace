// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
use crate::model::KeyboardLayout;
use eframe::egui::{self, Ui};
use glospace_core::presets::{
    Color, CompositionPreview, OuterEffect, OuterEffectSettings, OuterPalette,
    OuterPaletteSettings, PaletteEffect, Preset, PresetLighting,
};

// A preset carries exactly one lighting operation. Retain the alternate
// drafts while switching, sharing the custom table across both override modes.
#[derive(Clone, Default)]
struct Alternatives {
    // Only compare saved layers on a mode switch. A library Apply can change
    // what an inactive profile editor should offer without losing selections.
    saved: Option<(Option<PresetLighting>, Option<PresetLighting>)>,
    shared: Option<PresetLighting>,
    custom: std::collections::BTreeMap<String, glospace_core::presets::KeyOverride>,
    composition: Option<PresetLighting>,
}

pub(super) fn selector(
    ui: &mut Ui,
    preset: &mut Preset,
    default: &Color,
    device: Option<&crate::model::DeviceSettings>,
) {
    let current = match &preset.lighting {
        Some(PresetLighting::StaticComposition { .. }) => 2,
        Some(PresetLighting::PerKey { .. }) => 1,
        None => 3,
        _ => 0,
    };
    let mut choice = current;
    ui.horizontal_wrapped(|ui| {
        ui.selectable_value(&mut choice, 0, "Shared effect")
            .on_hover_text("Change the base across keys, badge and strips.");
        ui.selectable_value(&mut choice, 1, "Individual keys")
            .on_hover_text("Replace overrides and leave the base unchanged.");
        ui.add_enabled_ui(preset.layout == KeyboardLayout::Iso, |ui| {
            ui.selectable_value(&mut choice, 2, "Keybed + outer")
                .on_hover_text(
                    "Static keybed, shared strips and optional custom key or badge colors.",
                );
        });
    });
    if current == choice {
        return;
    }
    let id = ui.make_persistent_id(("alternatives", preset.layout.label()));
    let saved = device.map(|d| {
        (
            d.layer().lighting.clone(),
            d.layer().retained_lighting.clone(),
        )
    });
    let mut alt = ui
        .data_mut(|d| d.remove_temp::<Alternatives>(id))
        .filter(|alt| alt.saved == saved)
        .unwrap_or_else(|| {
            let mut alt = Alternatives {
                saved,
                ..Default::default()
            };
            if let Some(device) = device {
                alt.custom = device
                    .profile()
                    .lighting
                    .per_key
                    .iter()
                    .map(|(id, k)| {
                        (
                            id.clone(),
                            Color {
                                rgb: k.color,
                                brightness: k.brightness,
                            }
                            .into(),
                        )
                    })
                    .collect();
                if device.layer().lighting.is_some() {
                    alt.custom.clear();
                }
                if current != 0 {
                    let c = device.profile().lighting.palette;
                    alt.shared = Some(PresetLighting::Zones {
                        keybed: Some(Color {
                            rgb: c.color,
                            brightness: c.brightness,
                        }),
                        side: None,
                    });
                }
                match &device.layer().retained_lighting {
                    Some(PresetLighting::PerKey { keys }) => alt.custom = keys.clone(),
                    Some(effect @ PresetLighting::StaticComposition { keys, .. }) => {
                        alt.custom = keys.clone();
                        alt.composition = Some(effect.clone());
                    }
                    Some(effect) => alt.shared = Some(effect.clone()),
                    None => {}
                }
            }
            alt
        });
    if current == 0 {
        alt.shared = preset.lighting.take();
    }
    if current == 1 || current == 2 {
        let mut previous = preset.lighting.take().unwrap();
        if let PresetLighting::PerKey { keys } | PresetLighting::StaticComposition { keys, .. } =
            &mut previous
        {
            alt.custom = std::mem::take(keys);
        }
        if current == 2 {
            alt.composition = Some(previous);
        }
    }
    preset.lighting = if choice == 0 {
        Some(alt.shared.take().unwrap_or_else(|| PresetLighting::Zones {
            keybed: Some(default.clone()),
            side: None,
        }))
    } else {
        let keys = std::mem::take(&mut alt.custom);
        if choice == 1 {
            Some(PresetLighting::PerKey { keys })
        } else if let Some(mut restored) = alt.composition.take() {
            if let PresetLighting::StaticComposition { keys: table, .. } = &mut restored {
                *table = keys;
            }
            Some(restored)
        } else {
            Some(PresetLighting::StaticComposition {
                keybed: Color {
                    rgb: [255, 0, 255],
                    brightness: 40,
                },
                outer: default.clone(),
                outer_breathing_speed: None,
                outer_palette: None,
                outer_effect: None,
                keys,
            })
        }
    };
    ui.data_mut(|d| d.insert_temp(id, alt));
}
pub(super) fn outer_controls(
    ui: &mut Ui,
    outer: &mut Color,
    breathing: &mut Option<u8>,
    palette: &mut Option<OuterPaletteSettings>,
    animation: &mut Option<OuterEffectSettings>,
) {
    let speed = (*breathing)
        .or(palette.map(|p| p.speed))
        .or(animation.map(|w| w.speed))
        .unwrap_or(75);
    let current = animation
        .map(|v| v.effect.label())
        .or_else(|| palette.map(|v| v.effect.linked().label()))
        .unwrap_or(if breathing.is_some() {
            "Breathing"
        } else {
            "Solid"
        });
    egui::ComboBox::from_id_salt("outer-choice")
        .width(206.)
        .selected_text(current)
        .show_ui(ui, |ui| {
            if ui
                .selectable_label(
                    breathing.is_none() && palette.is_none() && animation.is_none(),
                    "Solid",
                )
                .clicked()
            {
                (*breathing, *palette, *animation) = (None, None, None);
            }
            if ui
                .selectable_label(breathing.is_some(), "Breathing")
                .clicked()
            {
                (*breathing, *palette, *animation) = (Some(speed), None, None);
            }
            for effect in [
                OuterPalette::AcidMode,
                OuterPalette::Rainbow,
                OuterPalette::GloriousMode,
                OuterPalette::HeartbeatSensor,
            ] {
                if ui
                    .selectable_label(
                        palette.is_some_and(|p| p.effect == effect),
                        effect.linked().label(),
                    )
                    .clicked()
                {
                    let settings = OuterPaletteSettings {
                        effect,
                        speed: speed.max(1),
                    };
                    (*breathing, *palette, *animation) = (None, Some(settings), None);
                }
            }
            for reactive in [false, true] {
                ui.separator();
                ui.label(if reactive {
                    "On keypress"
                } else {
                    "Continuous RGB"
                });
                for effect in OuterEffect::ALL
                    .into_iter()
                    .filter(|e| e.reactive() == reactive)
                {
                    if ui
                        .selectable_label(
                            animation.is_some_and(|w| w.effect == effect),
                            effect.label(),
                        )
                        .clicked()
                    {
                        (*breathing, *palette, *animation) =
                            (None, None, Some(OuterEffectSettings { effect, speed }));
                    }
                }
            }
        });
    ui.push_id("outer", |ui| {
        if let Some(p) = palette {
            super::brightness::base(ui, &mut outer.brightness);
            ui.add(egui::Slider::new(&mut p.speed, 1..=100).text("Speed %"));
        } else {
            super::base_color(ui, outer);
            if let Some(speed) = breathing
                .as_mut()
                .or_else(|| animation.as_mut().map(|w| &mut w.speed))
            {
                ui.add(egui::Slider::new(speed, 0..=100).text("Speed %"));
            }
        }
    });
}

type Strip = [[u8; 3]; 6];
type Frame = (Strip, Strip, [u8; 3]);

// Six positions per strip and one exposed badge coordinate. Wave seeds follow
// LED 2f28. Other envelopes illustrate observations, not measured firmware timing.
pub(super) fn rgb_frame(
    effect: OuterEffect,
    peak: [u8; 3],
    frame: f32,
    spatial: impl Fn(egui::Vec2) -> [u8; 3],
) -> Frame {
    let ticks = frame * 6. / 11.;
    let time = frame * 0.75 / 60.;
    let pixel = |side: usize, row: usize| {
        let triangle = |t: f32| 1. - (2. * t.fract() - 1.).abs();
        let wave = |seeds: [f32; 3]| triangle((seeds[side] + ticks * 2.) / 200.);
        let level = match effect {
            OuterEffect::Wave1 => wave([425., 25., 75.]),
            OuterEffect::SpiralingWave => wave([40., 400., 360.]),
            OuterEffect::DigitalTimes => {
                // Approximate scattered fades. Stagger births independently on
                // each strip, without suggesting a traveling wave.
                // Two overlapping births per old fade interval. A new spot
                // never truncates the previous one.
                let t = time * 6. + side as f32 * 0.37;
                (0..=1)
                    .filter_map(|age| {
                        let birth = (t.floor() as u32).checked_sub(age)?;
                        let seed =
                            birth.wrapping_mul(2654435761) ^ (side as u32).wrapping_mul(0x9e3779b9);
                        let spot = ((seed ^ (seed >> 16)) % 6) as usize;
                        (row == spot).then_some(1. - (t.fract() + age as f32) * 0.5)
                    })
                    .fold(0., f32::max)
            }
            OuterEffect::Wave2
            | OuterEffect::Matrix2
            | OuterEffect::Matrix3
            | OuterEffect::Pingpong
            | OuterEffect::Kamehemeha
            | OuterEffect::RippleGraff
            | OuterEffect::FastRunWithoutTrace => {
                let x = [0., 1., 0.875][side];
                return spatial(egui::vec2(x, (row as f32 + 0.5) / 6.));
            }
        };
        peak.map(|v| (f32::from(v) * level).round() as u8)
    };
    (
        std::array::from_fn(|i| pixel(0, i)),
        std::array::from_fn(|i| pixel(1, i)),
        pixel(2, 0),
    )
}

// Glorious assigns both edges to group 9. Heartbeat reaches the two
// endpoints at different times. Other palettes use the same vertical samples.
pub(super) fn palette_frame(effect: PaletteEffect, speed: u8, gain: u8, frame: f32) -> Frame {
    let scale = |rgb: [u8; 3]| rgb.map(|v| (u16::from(v) * u16::from(gain) / 100) as u8);
    if effect == PaletteEffect::GloriousMode {
        let group = |i| scale(super::palette::glorious_group(i, frame, speed.into()));
        return ([group(9.); 6], [group(9.); 6], group(7.));
    }
    let pixel = |x, i: usize| {
        let y = (i as f32 + 0.5) / 6.;
        scale(super::palette::pixel(effect, x, y, frame, speed.into()))
    };
    (
        std::array::from_fn(|i| pixel(0., i)),
        std::array::from_fn(|i| pixel(1., i)),
        pixel(0.875, 0),
    )
}

pub(super) fn cell(
    preview: &CompositionPreview,
    id: &str,
    outer: [u8; 3],
    tick: u32,
) -> ([u8; 3], &'static str, bool) {
    let key = if id == "Badge" {
        let Some(badge) = &preview.badge else {
            return (outer, "shared base", false);
        };
        badge
    } else {
        &preview.keys[id]
    };
    let origin = if key.breathing() {
        "Breathing"
    } else if id == "Badge" {
        "static badge"
    } else if key.custom {
        "custom"
    } else {
        "generated"
    };
    (key.sample(tick), origin, key.custom)
}

#[cfg(test)]
mod tests {
    use super::super::live::sample_strips as rgb_frame;
    use super::*;
    use glospace_core::presets::{preset_plan, PresetKind, PresetPlan};

    #[test]
    fn outer_effects_share_a_base_but_sample_different_phases() {
        for effect in [
            OuterEffect::Wave1,
            OuterEffect::Wave2,
            OuterEffect::SpiralingWave,
        ] {
            let first = rgb_frame(effect, 75, [0, 100, 0], 0.);
            let later = rgb_frame(effect, 75, [0, 100, 0], 10.);
            assert_ne!(first, later);
            assert_eq!(later.0 == later.1, effect == OuterEffect::Wave1);
            // Opposite slopes can meet at the same brightness in frame zero.
            assert_ne!(later.0, [later.2; 6]);
            assert_eq!(
                rgb_frame(effect, 0, [0; 3], 80.),
                ([[0; 3]; 6], [[0; 3]; 6], [0; 3])
            );
            assert_ne!(rgb_frame(effect, 0, [0, 100, 0], 10.), later);
        }
    }

    #[test]
    fn outer_palette_groups_follow_the_led_coordinate_tables() {
        use PaletteEffect::*;
        for mode in [AcidMode, Rainbow, GloriousMode] {
            let (edges, right, badge) = palette_frame(mode, 75, 50, 0.);
            assert_eq!(edges, right);
            assert_eq!(edges.iter().all(|c| *c == edges[0]), mode != Rainbow);
            assert_eq!(badge == edges[0], mode != GloriousMode);
            assert_ne!(edges, palette_frame(mode, 75, 50, 90.).0);
            assert_eq!(
                palette_frame(mode, 75, 0, 90.),
                ([[0; 3]; 6], [[0; 3]; 6], [0; 3])
            );
        }
    }

    #[test]
    fn strip_previews_show_observed_motion_and_honor_zero_gain() {
        let dark = [[0; 3]; 6];
        for effect in OuterEffect::ALL {
            let frame = |t| rgb_frame(effect, 75, [255, 0, 0], t);
            let start = frame(0.);
            let mut left = false;
            let mut right = false;
            for t in 0..120 {
                let (l, r, _) = frame(t as f32);
                left |= l != start.0;
                right |= r != start.1;
                assert_eq!(
                    rgb_frame(effect, 75, [0; 3], t as f32),
                    (dark, dark, [0; 3])
                );
            }
            assert!(left && right, "{effect:?}");
            if effect.reactive() {
                assert_eq!(frame(120.), (dark, dark, [0; 3]));
            }
            if effect == OuterEffect::Pingpong {
                assert_eq!(start.1, dark);
                assert_eq!(start.0, frame(30. * 11. / 26.).1);
            }
            if effect == OuterEffect::Matrix2 {
                assert_ne!(start.0, start.1);
            }
        }
        let (left, right, _) = palette_frame(PaletteEffect::HeartbeatSensor, 75, 50, 0.);
        assert_ne!(left, right);
        assert_ne!(left, dark);
        assert_ne!(right, dark);
    }

    #[test]
    fn digital_fades_do_not_drive_overrides_or_badge() {
        use glospace_core::presets::KeyOverride;
        let mut preset = Preset::empty("Mixed", KeyboardLayout::Iso);
        preset.kind = PresetKind::Lighting;
        let pulse = |rgb, brightness| KeyOverride {
            rgb,
            brightness,
            breathing: true,
        };
        preset.lighting = Some(PresetLighting::StaticComposition {
            keybed: Color {
                rgb: [255, 0, 255],
                brightness: 40,
            },
            outer: Color {
                rgb: [0, 255, 0],
                brightness: 45,
            },
            outer_breathing_speed: None,
            outer_palette: None,
            outer_effect: Some(OuterEffectSettings {
                effect: OuterEffect::DigitalTimes,
                speed: 75,
            }),
            keys: std::collections::BTreeMap::from([
                ("KeyS".into(), pulse([0, 0, 255], 100)),
                ("KeyD".into(), pulse([0, 0, 255], 25)),
                ("Badge".into(), pulse([255, 96, 0], 100)),
            ]),
        });
        let PresetPlan::StaticComposition(view) = preset_plan(&preset, 0, 0).unwrap() else {
            panic!()
        };
        for frame in [0., 10., 60., 90.] {
            let (left, right, base) =
                rgb_frame(OuterEffect::DigitalTimes, 75, view.outer_rgb, frame);
            for edge in [left, right] {
                assert!((1..=2).contains(&edge.iter().filter(|rgb| rgb[1] > 0).count()));
                assert!(edge.iter().all(|rgb| rgb[0] == 0 && rgb[2] == 0));
            }
            assert_eq!(cell(&view, "KeyS", base, 1000).0, [0, 0, 127]);
            assert_eq!(cell(&view, "KeyD", base, 1000).0, [0, 0, 32]);
            assert_eq!(cell(&view, "Badge", base, 1000).0, [127, 48, 0]);
            assert_eq!(cell(&view, "Badge", base, 2000).0, [0; 3]);
            assert_eq!(cell(&view, "KeyQ", base, 2000).0, [102, 0, 102]);
        }
    }

    #[test]
    fn only_a_following_badge_changes_with_the_strip_envelope() {
        let mut preset = Preset::empty("B", KeyboardLayout::Iso);
        preset.kind = PresetKind::Lighting;
        let red = Color {
            rgb: [255, 0, 0],
            brightness: 100,
        };
        for pinned in [false, true] {
            let mut keys = std::collections::BTreeMap::from([("KeyA".into(), red.clone().into())]);
            if pinned {
                keys.insert("Badge".into(), red.clone().into());
            }
            preset.lighting = Some(PresetLighting::StaticComposition {
                keybed: Color {
                    rgb: [255, 0, 255],
                    brightness: 40,
                },
                outer: Color {
                    rgb: [18, 52, 255],
                    brightness: 45,
                },
                outer_breathing_speed: Some(75),
                outer_palette: None,
                outer_effect: None,
                keys,
            });
            let PresetPlan::StaticComposition(preview) = preset_plan(&preset, 0, 0).unwrap() else {
                panic!()
            };
            for outer in [[0; 3], preview.outer_rgb] {
                assert_eq!(
                    cell(&preview, "KeyA", outer, 2000),
                    ([255, 0, 0], "custom", true)
                );
                assert_eq!(
                    cell(&preview, "KeyS", outer, 2000),
                    ([102, 0, 102], "generated", false)
                );
                let (rgb, _, custom) = cell(&preview, "Badge", outer, 2000);
                assert_eq!(custom, pinned);
                assert_eq!(rgb, if pinned { red.rgb } else { outer });
            }
        }
    }
}
