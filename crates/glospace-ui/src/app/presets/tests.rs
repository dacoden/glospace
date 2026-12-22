// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
use super::*;
use glospace_core::presets::preset_operations;
use glospace_core::{model::AppConfig, DeviceDescriptor};

fn app() -> GloSpaceApp {
    let mut config = AppConfig::default();
    config.ensure_device("fixture", KeyboardLayout::Iso);
    let mut app = GloSpaceApp::from_config(config, "/not-a-config".into(), "Test".into(), true);
    app.selected_device_id = Some("fixture".into());
    app.devices.push(DeviceDescriptor {
        id: "fixture".into(),
        path: "/not-a-device".into(),
        name: "Fixture".into(),
        device_type: "keyboard".into(),
        layout: "ISO".into(),
        vendor_id: 0x342d,
        product_id: 0xe3f0,
    });
    app
}

fn render(app: &mut GloSpaceApp) {
    let context = egui::Context::default();
    let mut output = context.run_ui(Default::default(), |ui| {
        app.presets_ui(ui, PresetKind::Performance);
    });
    output.textures_delta.clear();
}

#[test]
fn preset_pages_preserve_drafts_across_library_and_hardware_selection_without_jobs() {
    let mut app = app();
    app.preset_editor.selected = "fps".into();
    render(&mut app);
    app.preset_editor.drafts.get_mut("fps").unwrap().name = "Unfinished draft".into();
    app.preset_editor.selected = "typing".into();
    render(&mut app);
    app.observe_hardware("fixture", (2, 1), true);
    app.preset_editor.selected = "fps".into();
    render(&mut app);
    assert_eq!(app.preset_editor.drafts["fps"].name, "Unfinished draft");
    assert_eq!(app.config.presets["fps"].name, "FPS");
    assert!(app.receiver.is_none());
    assert!(app.save_after.is_none());
    assert_eq!(app.config.device("fixture").unwrap().selected_profile, 2);
    assert!(app.config.preset_assignments.is_empty());
}

#[test]
fn separate_editors_and_zone_modes_render_without_cross_category_changes() {
    use glospace_core::presets::{Color, PresetLighting};
    let mut app = app();
    let mut light = Preset::empty("Custom lights", KeyboardLayout::Iso);
    light.kind = PresetKind::Lighting;
    app.config.insert_preset("lights", light.clone()).unwrap();
    let original = app.config.clone();
    for id in ["fps", "moba", "mmo", "gaming", "typing"] {
        app.preset_editor.selected = id.into();
        render(&mut app);
    }
    app.preset_editor.drafts.get_mut("typing").unwrap().name = "Performance draft".into();
    app.lighting_preset_editor.selected = "lights".into();
    let color = Color {
        rgb: [0, 203, 255],
        brightness: 40,
    };
    for mode in [
        PresetLighting::Solid {
            color: color.clone(),
        },
        PresetLighting::PerKey {
            keys: BTreeMap::from([("KeyA".into(), color.clone().into())]),
        },
        PresetLighting::Zones {
            keybed: Some(color.clone()),
            side: None,
        },
        PresetLighting::Zones {
            keybed: None,
            side: Some(color.clone()),
        },
        PresetLighting::Zones {
            keybed: Some(color.clone()),
            side: Some(color.clone()),
        },
    ] {
        let mut draft = light.clone();
        draft.lighting = Some(mode);
        app.lighting_preset_editor
            .drafts
            .insert("lights".into(), draft);
        let context = egui::Context::default();
        let mut output = context.run_ui(Default::default(), |ui| {
            ui.push_id("performance-page", |ui| app.performance_ui(ui));
            ui.push_id("lighting-page", |ui| app.lighting_ui(ui));
        });
        output.textures_delta.clear();
    }
    assert_eq!(app.preset_editor.drafts["typing"].name, "Performance draft");
    assert!(app.lighting_preset_editor.drafts["lights"]
        .performance
        .is_none());
    assert!(app.preset_editor.drafts["typing"].lighting.is_none());
    assert_eq!(app.config, original);
    assert!(app.receiver.is_none());
}

#[test]
fn mappings_use_shared_model_and_cannot_trigger_worker_or_modify_hardware_drafts() {
    let mut app = app();
    let original = app.config.devices.clone();
    app.config.assign_preset("fixture", 1, "fps", 2).unwrap();
    app.preset_editor.selected = "fps".into();
    render(&mut app);
    assert_eq!(
        app.config.assigned_preset("fixture", 1, 2).unwrap().0,
        "fps"
    );
    assert_eq!(app.config.devices, original);
    assert!(app.receiver.is_none());
    let plan = preset_operations(&app.config.presets["fps"], 1, 2).unwrap();
    assert!(plan
        .iter()
        .all(|op| matches!(op.name(), "set-rapid-trigger" | "set-input-latency")));
}

fn render_lights(ctx: &egui::Context, app: &mut GloSpaceApp) -> String {
    ctx.memory_mut(|m| m.set_everything_is_visible(true));
    let mut out = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1400.0, 2800.0),
            )),
            ..Default::default()
        },
        |ui| app.lighting_ui(ui),
    );
    out.textures_delta.clear();
    out.shapes
        .into_iter()
        .filter_map(|s| match s.shape {
            egui::Shape::Text(t) => Some(t.galley.text().to_owned()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn same_effect_colors_stay_independent_in_named_drafts_and_profile_settings() {
    use glospace_core::presets::Color;

    let mut app = app();
    let ctx = egui::Context::default();
    let effect = |rgb| PresetLighting::LinkedBreathing {
        color: Color {
            rgb,
            brightness: 45,
        },
        speed: 75,
    };
    let mut original = Preset::empty("Blue", KeyboardLayout::Iso);
    original.kind = PresetKind::Lighting;
    original.lighting = Some(effect([18, 52, 255]));
    app.config.insert_preset("blue", original.clone()).unwrap();
    let mut editor = Editor {
        kind: PresetKind::Lighting,
        selected: "blue".into(),
        ..Editor::default()
    };
    editor.create(&mut app, true).unwrap();
    let copy = editor.selected.clone();
    app.lighting_preset_editor = editor;
    app.observe_hardware("fixture", (0, 0), true);
    render_lights(&ctx, &mut app);
    let orange = effect([255, 96, 16]);
    app.lighting_preset_editor
        .drafts
        .get_mut(&copy)
        .unwrap()
        .lighting = Some(orange.clone());
    app.lighting_preset_editor.selected = "blue".into();
    assert!(render_lights(&ctx, &mut app).contains("#1234FF"));
    app.lighting_preset_editor.selected = copy.clone();
    assert!(render_lights(&ctx, &mut app).contains("#FF6010"));
    assert_eq!(app.config.presets[&copy].lighting, original.lighting);

    // Exercise the local library and submission merges without running a job.
    let edited = app.lighting_preset_editor.current(&app).unwrap();
    app.config.update_preset(&copy, edited.clone()).unwrap();
    let device = app.config.device_mut("fixture").unwrap();
    original.record_applied(device, 0, 0).unwrap();
    edited.record_applied(device, 1, 0).unwrap();
    app.observe_hardware("fixture", (1, 0), true);
    app.observe_hardware("fixture", (0, 0), true);
    assert_eq!(app.lighting_preset_editor.selected, copy);
    assert!(render_lights(&ctx, &mut app).contains("#FF6010"));
    app.lighting_preset_editor.selected.clear();
    assert!(render_lights(&ctx, &mut app).contains("#1234FF"));
    app.observe_hardware("fixture", (1, 0), true);
    assert!(render_lights(&ctx, &mut app).contains("#FF6010"));
    assert_eq!(app.config.presets["blue"], original);
    assert_eq!(app.config.presets[&copy], edited);
    for (profile, expected) in [(0, [18, 52, 255]), (1, [255, 96, 16])] {
        let saved = &app.config.device("fixture").unwrap().profiles[profile];
        let draft = Preset::workspace_draft(PresetKind::Lighting, saved, 0).unwrap();
        let glospace_core::presets::PresetPlan::LinkedBreathing(effect) =
            glospace_core::presets::preset_plan(&draft, profile as u8, 0).unwrap()
        else {
            panic!("expected Breathing");
        };
        assert_eq!(effect.rgb(), expected);
    }
    assert!(app.receiver.is_none() && app.save_after.is_none());
}

#[test]
fn breathing_editor_works_offline_and_keeps_draft_across_hardware_changes() {
    use glospace_core::presets::{Color, PresetLighting};

    let mut app = app();
    let mut preset = Preset::empty("Breathe", KeyboardLayout::Iso);
    preset.kind = PresetKind::Lighting;
    preset.lighting = Some(PresetLighting::LinkedBreathing {
        color: Color {
            rgb: [0, 203, 255],
            brightness: 41,
        },
        speed: 74,
    });
    app.config.insert_preset("pulse", preset.clone()).unwrap();
    app.lighting_preset_editor.selected = "pulse".into();
    app.selected_device_id = None;

    let ctx = egui::Context::default();
    let offline = render_lights(&ctx, &mut app);
    assert!(
        offline.contains("Breathing")
            && !offline.contains("inverse step")
            && !offline.contains("effect details"),
        "{offline}"
    );
    let draft = app.lighting_preset_editor.drafts.get_mut("pulse").unwrap();
    let Some(PresetLighting::LinkedBreathing { speed, .. }) = &mut draft.lighting else {
        panic!("missing effect draft")
    };
    *speed = 26;
    app.selected_device_id = Some("fixture".into());
    app.observe_hardware("fixture", (2, 1), true);
    let active = render_lights(&ctx, &mut app);
    assert!(
        matches!(glospace_core::presets::preset_plan(&app.lighting_preset_editor.drafts["pulse"],2,1).unwrap(),glospace_core::presets::PresetPlan::LinkedBreathing(effect) if effect.effective_speed()==30)
    );
    assert!(!active.contains("Existing key and badge overrides stay in place"));
    assert!(active.lines().any(|label| label == "Apply"));
    assert!(app.receiver.is_none());
    assert_eq!(app.config.presets["pulse"], preset);
    assert!(app.receiver.is_none());
    assert!(app.save_after.is_none());
}

#[test]
fn effect_selector_preserves_keybed_color_and_is_absent_for_independent_sides() {
    use glospace_core::presets::{Color, PresetLighting};
    let mut preset = Preset::empty("Fixture", KeyboardLayout::Iso);
    let color = Color {
        rgb: [12, 34, 56],
        brightness: 87,
    };
    preset.kind = PresetKind::Lighting;
    preset.lighting = Some(PresetLighting::Zones {
        keybed: Some(color.clone()),
        side: None,
    });
    let ctx = egui::Context::default();
    let frame = |preset: &mut Preset, label: &str, events| {
        let mut out = ctx.run_ui(
            egui::RawInput {
                events,
                ..Default::default()
            },
            |ui| {
                let scope = preset.lighting.as_mut().unwrap();
                if let Some((color, speed)) = controls::single_color(
                    scope,
                    &Color {
                        rgb: [0, 203, 255],
                        brightness: 40,
                    },
                    50,
                ) {
                    for (name, option) in controls::options_for(color, speed) {
                        ui.selectable_value(scope, option, name);
                    }
                }
                controls::settings(ui, preset);
            },
        );
        out.textures_delta.clear();
        out.shapes.into_iter().find_map(|s| match s.shape {
            egui::Shape::Text(t) if t.galley.text() == label => Some(t.pos + t.galley.size() * 0.5),
            _ => None,
        })
    };
    let select = |preset: &mut Preset, label: &str| {
        let pos = frame(preset, label, vec![]).expect("keybed effect selector");
        for pressed in [true, false] {
            frame(
                preset,
                label,
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: Default::default(),
                    },
                ],
            );
        }
    };
    let original = preset.clone();
    select(&mut preset, "Linked Breathing");
    assert_eq!(
        preset.lighting,
        Some(PresetLighting::LinkedBreathing {
            color: color.clone(),
            speed: 50
        })
    );
    select(&mut preset, "Ripple Graff");
    assert!(matches!(
        preset.lighting,
        Some(PresetLighting::RippleGraff { speed: 50, .. })
    ));
    select(&mut preset, "Pass Without Trace");
    assert!(matches!(
        preset.lighting,
        Some(PresetLighting::PassWithoutTrace { speed: 50, .. })
    ));
    select(&mut preset, "Wave #1");
    assert_eq!(
        preset.lighting,
        Some(PresetLighting::Wave1 {
            color: color.clone(),
            speed: 50
        })
    );
    select(&mut preset, "Wave #2");
    assert_eq!(
        preset.lighting,
        Some(PresetLighting::Wave2 {
            color: color.clone(),
            speed: 50
        })
    );
    for (label, expected) in [
        (
            "Spiraling Wave",
            PresetLighting::SpiralingWave {
                color: color.clone(),
                speed: 50,
            },
        ),
        (
            "Matrix 2",
            PresetLighting::Matrix2 {
                color: color.clone(),
                speed: 50,
            },
        ),
        (
            "Matrix 3",
            PresetLighting::Matrix3 {
                color: color.clone(),
                speed: 50,
            },
        ),
        (
            "Fast Run Without Trace",
            PresetLighting::FastRunWithoutTrace {
                color: color.clone(),
                speed: 50,
            },
        ),
        (
            "Digital Times",
            PresetLighting::DigitalTimes {
                color: color.clone(),
                speed: 50,
            },
        ),
        (
            "Kamehemeha",
            PresetLighting::Kamehemeha {
                color: color.clone(),
                speed: 50,
            },
        ),
        (
            "Pingpong",
            PresetLighting::Pingpong {
                color: color.clone(),
                speed: 50,
            },
        ),
    ] {
        select(&mut preset, label);
        assert_eq!(preset.lighting.as_ref(), Some(&expected));
    }
    select(&mut preset, "Surmount");
    assert_eq!(
        preset.lighting,
        Some(PresetLighting::Surmount {
            color: color.clone(),
            speed: 50
        })
    );
    select(&mut preset, "Solid");
    assert_eq!(preset, original);
    for (label, expected) in [
        (
            "Glorious Mode",
            PresetLighting::GloriousMode {
                brightness: 87,
                speed: 50,
            },
        ),
        (
            "Acid Mode",
            PresetLighting::AcidMode {
                brightness: 87,
                speed: 50,
            },
        ),
        (
            "Rainbow",
            PresetLighting::Rainbow {
                brightness: 87,
                speed: 50,
            },
        ),
        (
            "Heartbeat Sensor",
            PresetLighting::HeartbeatSensor {
                brightness: 87,
                speed: 50,
            },
        ),
        ("Off", PresetLighting::Off {}),
    ] {
        select(&mut preset, label);
        assert_eq!(preset.lighting.as_ref(), Some(&expected));
    }
    assert!(frame(&mut preset, "Speed %", vec![]).is_none());
    assert!(frame(&mut preset, "Brightness %", vec![]).is_none());
    preset.lighting = Some(PresetLighting::Zones {
        keybed: Some(color.clone()),
        side: Some(color),
    });
    assert!(frame(&mut preset, "Ripple Graff", vec![]).is_none());
}

#[test]
fn saved_reactive_effect_previews_and_requires_explicit_confirmation() {
    use glospace_core::presets::{Color, PresetLighting};
    let mut app = app();
    let ctx = egui::Context::default();
    let color = Color {
        rgb: [0x12, 0x34, 0xff],
        brightness: 41,
    };
    app.observe_hardware("fixture", (0, 0), true);
    for (id, lighting) in [
        (
            "ripple",
            PresetLighting::RippleGraff {
                color: color.clone(),
                speed: 74,
            },
        ),
        (
            "trace",
            PresetLighting::PassWithoutTrace { color, speed: 74 },
        ),
    ] {
        let mut preset = Preset::empty(id, KeyboardLayout::Iso);
        preset.kind = PresetKind::Lighting;
        preset.lighting = Some(lighting);
        app.config.insert_preset(id, preset).unwrap();
        app.saved_config = Some(app.config.clone());
        app.lighting_preset_editor.selected = id.into();
        let text = render_lights(&ctx, &mut app);
        assert!(text.contains("Speed %"));
        assert!(!text.contains("Effective brightness"));
        assert!(preset_operations(&app.config.presets[id], 0, 0).unwrap()[0]
            .description()
            .contains("50/100"));
        assert!(text.lines().any(|label| label == "Apply"));
        assert!(app.receiver.is_none());
        assert!(app.receiver.is_none());
    }
}

#[test]
fn saved_waves_offer_manual_apply_for_sampled_pairs() {
    use glospace_core::presets::{Color, PresetLighting};
    let mut app = app();
    let ctx = egui::Context::default();
    let color = Color {
        rgb: [0x12, 0x34, 0xff],
        brightness: 41,
    };
    app.observe_hardware("fixture", (0, 0), true);
    for (id, lighting) in [
        (
            "wave1",
            PresetLighting::Wave1 {
                color: color.clone(),
                speed: 74,
            },
        ),
        ("wave2", PresetLighting::Wave2 { color, speed: 74 }),
    ] {
        let mut preset = Preset::empty(id, KeyboardLayout::Iso);
        preset.kind = PresetKind::Lighting;
        preset.lighting = Some(lighting);
        app.config.insert_preset(id, preset).unwrap();
        app.saved_config = Some(app.config.clone());
        app.lighting_preset_editor.selected = id.into();
        let text = render_lights(&ctx, &mut app);
        assert!(text.contains("Speed %"));
        assert!(!text.contains("Effective brightness"));
        assert!(preset_operations(&app.config.presets[id], 0, 0).unwrap()[0]
            .description()
            .contains("50/100"));
        assert!(text.lines().any(|label| label == "Apply"));
        assert!(app.receiver.is_none());
    }
}

#[test]
fn pattern_range_expansion_still_requires_manual_confirmation() {
    use glospace_core::presets::{Color, PresetLighting};
    let mut app = app();
    let ctx = egui::Context::default();
    let color = Color {
        rgb: [18, 52, 255],
        brightness: 41,
    };
    app.observe_hardware("fixture", (0, 0), true);
    for (id, lighting) in [
        (
            "spiral",
            PresetLighting::SpiralingWave {
                color: color.clone(),
                speed: 74,
            },
        ),
        (
            "matrix2",
            PresetLighting::Matrix2 {
                color: color.clone(),
                speed: 74,
            },
        ),
        (
            "fast",
            PresetLighting::FastRunWithoutTrace {
                color: color.clone(),
                speed: 74,
            },
        ),
        (
            "digital",
            PresetLighting::DigitalTimes {
                color: color.clone(),
                speed: 74,
            },
        ),
        (
            "kame",
            PresetLighting::Kamehemeha {
                color: color.clone(),
                speed: 74,
            },
        ),
        (
            "pingpong",
            PresetLighting::Pingpong {
                color: color.clone(),
                speed: 74,
            },
        ),
        ("matrix3", PresetLighting::Matrix3 { color, speed: 74 }),
    ] {
        let mut preset = Preset::empty(id, KeyboardLayout::Iso);
        preset.kind = PresetKind::Lighting;
        preset.lighting = Some(lighting);
        app.config.insert_preset(id, preset).unwrap();
        app.saved_config = Some(app.config.clone());
        app.lighting_preset_editor.selected = id.into();
        let text = render_lights(&ctx, &mut app);
        assert!(
            text.lines().any(|label| label == "Apply")
                && !text.contains("Planned operations")
                && !text.contains("Local preview")
        );
        assert!(app.receiver.is_none());
        if id == "fast" {
            assert!(text.contains("Speed %"));
        }
        let preset = app.lighting_preset_editor.drafts.get_mut(id).unwrap();
        match preset.lighting.as_mut().unwrap() {
            PresetLighting::SpiralingWave { speed, .. }
            | PresetLighting::Matrix2 { speed, .. }
            | PresetLighting::FastRunWithoutTrace { speed, .. }
            | PresetLighting::DigitalTimes { speed, .. }
            | PresetLighting::Kamehemeha { speed, .. }
            | PresetLighting::Pingpong { speed, .. }
            | PresetLighting::Matrix3 { speed, .. } => *speed = 25,
            _ => unreachable!(),
        }
        app.saved_config = Some(app.config.clone());

        let text = render_lights(&ctx, &mut app);
        assert!(text.lines().any(|label| label == "Apply"));
        assert!(app.receiver.is_none());
    }
}

#[test]
fn catalogue_apply_is_explicit_and_unverified_settings_clear_confirmation() {
    use glospace_core::presets::{Color, PresetLighting};
    let mut app = app();
    let ctx = egui::Context::default();
    app.observe_hardware("fixture", (0, 0), true);
    for (id, lighting, detail) in [
        ("off", PresetLighting::Off {}, "Off"),
        (
            "glorious",
            PresetLighting::GloriousMode {
                brightness: 41,
                speed: 74,
            },
            "Glorious Mode",
        ),
        (
            "acid",
            PresetLighting::AcidMode {
                brightness: 41,
                speed: 74,
            },
            "Acid Mode",
        ),
        (
            "rainbow",
            PresetLighting::Rainbow {
                brightness: 41,
                speed: 74,
            },
            "Rainbow",
        ),
        (
            "heartbeat",
            PresetLighting::HeartbeatSensor {
                brightness: 41,
                speed: 74,
            },
            "Heartbeat Sensor",
        ),
        (
            "surmount",
            PresetLighting::Surmount {
                color: Color {
                    rgb: [18, 52, 255],
                    brightness: 41,
                },
                speed: 74,
            },
            "Surmount",
        ),
    ] {
        let mut preset = Preset::empty(id, KeyboardLayout::Iso);
        preset.kind = PresetKind::Lighting;
        preset.lighting = Some(lighting);
        app.config.insert_preset(id, preset).unwrap();
        app.saved_config = Some(app.config.clone());
        app.lighting_preset_editor.selected = id.into();

        let text = render_lights(&ctx, &mut app);
        assert!(text.contains(detail), "{text}");
        assert_eq!(
            ctx.data(|d| d.get_temp::<bool>(egui::Id::new("apply-enabled")))
                .unwrap(),
            glospace_core::MANUAL_CONFIGURATION && id != "surmount",
            "{text}"
        );
        assert!(app.receiver.is_none());
        let preset = app.lighting_preset_editor.drafts.get_mut(id).unwrap();
        match preset.lighting.as_mut().unwrap() {
            PresetLighting::Off {} => {
                assert!(!text.contains("Speed %"));
                continue;
            }
            PresetLighting::Surmount { .. } => {
                assert!(text.contains("Physical Apply is disabled"));
                continue;
            }
            PresetLighting::GloriousMode { speed, .. }
            | PresetLighting::AcidMode { speed, .. }
            | PresetLighting::Rainbow { speed, .. }
            | PresetLighting::HeartbeatSensor { speed, .. } => *speed = 50,
            _ => unreachable!(),
        }
        app.saved_config = Some(app.config.clone());

        let text = render_lights(&ctx, &mut app);
        assert!(!text.contains("Supported speeds") && !text.contains("effect details"));
        assert!(text.lines().any(|label| label == "Apply"));
        assert!(app.receiver.is_none());
    }
}

#[test]
fn composition_preview_matches_every_iso_key_and_stays_offline() {
    use glospace_core::presets::{preset_plan, Color, PresetLighting, PresetPlan};
    let mut app = app();
    let mut preset = Preset::empty("Composed", KeyboardLayout::Iso);
    preset.kind = PresetKind::Lighting;
    let red = Color {
        rgb: [255, 0, 0],
        brightness: 100,
    };
    preset.lighting = Some(PresetLighting::PerKey {
        keys: BTreeMap::from([
            ("KeyA".into(), red.clone().into()),
            ("Badge".into(), red.into()),
        ]),
    });
    preset
        .set_composition(
            Color {
                rgb: [255, 0, 255],
                brightness: 40,
            },
            Color {
                rgb: [0, 203, 255],
                brightness: 40,
            },
        )
        .unwrap();
    let PresetPlan::StaticComposition(view) = preset_plan(&preset, 0, 0).unwrap() else {
        panic!()
    };
    let mut ids = std::collections::BTreeSet::new();
    for key in crate::keyboard::rows(KeyboardLayout::Iso)
        .iter()
        .flat_map(|row| row.iter())
    {
        assert_eq!(
            crate::keyboard::physical_key_id(KeyboardLayout::Iso, key.logical_id),
            Some(key.physical_id)
        );
        if key.logical_id != "Badge" {
            assert!(ids.insert(key.physical_id));
            assert_eq!(view.keys[key.logical_id].custom, key.logical_id == "KeyA");
        }
    }
    assert_eq!(ids.len(), view.keys.len());
    assert!(!ids.contains(&84));
    app.config.insert_preset("dual", preset.clone()).unwrap();
    let original = app.config.clone();
    app.lighting_preset_editor.selected = "dual".into();

    let mut output = egui::Context::default().run_ui(Default::default(), |ui| {
        app.presets_ui(ui, PresetKind::Lighting);
    });
    output.textures_delta.clear();
    assert_eq!(app.lighting_preset_editor.drafts["dual"], preset);
    assert!(app.receiver.is_none());
    assert!(app.receiver.is_none());
    assert_eq!(app.config, original);
}

#[test]
fn composition_apply_requires_active_target_and_deliberate_click() {
    use glospace_core::presets::Color;
    let mut app = app();
    let mut p = Preset::empty("Static ISO", KeyboardLayout::Iso);
    p.kind = PresetKind::Lighting;
    p.set_composition(
        Color {
            rgb: [255, 0, 255],
            brightness: 40,
        },
        Color {
            rgb: [0, 203, 255],
            brightness: 40,
        },
    )
    .unwrap();
    app.config.insert_preset("dual", p).unwrap();
    app.saved_config = Some(app.config.clone());
    app.lighting_preset_editor.selected = "dual".into();
    app.observe_hardware("fixture", (0, 0), true);
    let ctx = egui::Context::default();
    let text = render_lights(&ctx, &mut app);
    let hint = if glospace_core::MANUAL_CONFIGURATION {
        "entire override table"
    } else {
        glospace_core::shared_solid::NOT_IN_THIS_BUILD
    };
    for label in ["Outer lighting", hint, "Apply"] {
        assert!(text.contains(label), "{text}");
    }
    assert!(app.receiver.is_none());

    app.lighting_preset_editor
        .drafts
        .get_mut("dual")
        .unwrap()
        .name = "Unsaved".into();
    render_lights(&ctx, &mut app);
    assert!(app.receiver.is_none());
    app.lighting_preset_editor.drafts.clear();

    app.observe_hardware("fixture", (0, 1), true);
    render_lights(&ctx, &mut app);
    assert!(app.receiver.is_none());
}

#[test]
fn composition_animated_outer_and_custom_badge_are_explicit_in_saved_apply() {
    use glospace_core::presets::{Color, PresetLighting};
    let mut app = app();
    let mut p = Preset::empty("Static keys", KeyboardLayout::Iso);
    p.kind = PresetKind::Lighting;
    p.lighting = Some(PresetLighting::StaticComposition {
        keybed: Color {
            rgb: [255, 0, 255],
            brightness: 40,
        },
        outer: Color {
            rgb: [18, 52, 255],
            brightness: 45,
        },
        outer_breathing_speed: Some(74),
        outer_palette: None,
        outer_effect: None,
        keys: BTreeMap::from([(
            "Badge".into(),
            Color {
                rgb: [255, 0, 0],
                brightness: 100,
            }
            .into(),
        )]),
    });
    app.config.insert_preset("dual", p).unwrap();
    app.saved_config = Some(app.config.clone());
    app.lighting_preset_editor.selected = "dual".into();
    app.observe_hardware("fixture", (0, 0), true);
    let text = render_lights(&egui::Context::default(), &mut app);
    for label in [
        "Outer lighting",
        "Speed %",
        "Breathing",
        if glospace_core::MANUAL_CONFIGURATION {
            "entire override table"
        } else {
            glospace_core::shared_solid::NOT_IN_THIS_BUILD
        },
    ] {
        assert!(text.contains(label), "{text}");
    }
    assert!(app.receiver.is_none());
}

#[test]
fn saved_outer_animations_including_digital_times_require_consent() {
    use glospace_core::presets::{Color, OuterPalette, OuterPaletteSettings, PresetLighting};
    let mut app = app();
    let mut p = Preset::empty("Static keys", KeyboardLayout::Iso);
    p.kind = PresetKind::Lighting;
    let red = Color {
        rgb: [255, 0, 0],
        brightness: 100,
    };
    p.lighting = Some(PresetLighting::StaticComposition {
        keybed: Color {
            rgb: [255, 0, 255],
            brightness: 40,
        },
        outer: Color {
            rgb: [0, 203, 255],
            brightness: 45,
        },
        outer_breathing_speed: None,
        outer_effect: None,
        outer_palette: Some(OuterPaletteSettings {
            effect: OuterPalette::Rainbow,
            speed: 74,
        }),
        keys: BTreeMap::from([("Badge".into(), red.into())]),
    });
    app.config.insert_preset("dual", p).unwrap();
    app.saved_config = Some(app.config.clone());
    app.lighting_preset_editor.selected = "dual".into();
    app.observe_hardware("fixture", (0, 0), true);

    let text = render_lights(&egui::Context::default(), &mut app);
    for label in [
        "Rainbow",
        "Outer lighting",
        "Speed %",
        "Rainbow",
        if glospace_core::MANUAL_CONFIGURATION {
            "entire override table"
        } else {
            glospace_core::shared_solid::NOT_IN_THIS_BUILD
        },
    ] {
        assert!(text.contains(label), "{text}");
    }
    assert!(app.receiver.is_none());

    let Some(PresetLighting::StaticComposition {
        outer_effect,
        outer_palette,
        ..
    }) = &mut app.config.presets.get_mut("dual").unwrap().lighting
    else {
        panic!()
    };
    *outer_palette = None;
    *outer_effect = Some(glospace_core::presets::OuterEffectSettings {
        effect: glospace_core::presets::OuterEffect::Wave2,
        speed: 75,
    });
    // Simulate selecting the newly saved version, without the prior editor draft.
    app.lighting_preset_editor.drafts.remove("dual");
    app.saved_config = Some(app.config.clone());
    let text = render_lights(&egui::Context::default(), &mut app);
    assert!(
        text.contains("Wave #2") && !text.contains("preview-only"),
        "{text}"
    );
    assert!(app.receiver.is_none());
    let Some(PresetLighting::StaticComposition {
        outer_effect: Some(setting),
        ..
    }) = &mut app.config.presets.get_mut("dual").unwrap().lighting
    else {
        panic!()
    };
    setting.effect = glospace_core::presets::OuterEffect::DigitalTimes;
    // Simulate selecting the newly saved version, without the prior editor draft.
    app.lighting_preset_editor.drafts.remove("dual");
    app.saved_config = Some(app.config.clone());
    let text = render_lights(&egui::Context::default(), &mut app);
    assert!(
        text.contains("Digital Times") && text.contains("Outer lighting"),
        "{text}"
    );
    assert!(app.receiver.is_none());
}

#[test]
fn breathing_badge_or_key_never_sends_edits_without_apply() {
    use glospace_core::presets::{Color, KeyOverride, PresetLighting};
    for (name, composed) in [("KeyS", false), ("Badge", true)] {
        let mut app = app();
        let mut p = Preset::empty("Pulse", KeyboardLayout::Iso);
        p.kind = PresetKind::Lighting;
        p.lighting = Some(PresetLighting::PerKey {
            keys: BTreeMap::from([(
                name.into(),
                KeyOverride {
                    rgb: [255, 96, 0],
                    brightness: 100,
                    breathing: true,
                },
            )]),
        });
        if composed {
            let c = Color {
                rgb: [0, 203, 255],
                brightness: 40,
            };
            p.set_composition(c.clone(), c).unwrap();
        }
        app.config.insert_preset("pulse", p).unwrap();
        app.saved_config = Some(app.config.clone());
        app.lighting_preset_editor.selected = "pulse".into();
        app.observe_hardware("fixture", (0, 0), true);
        let text = render_lights(&egui::Context::default(), &mut app);
        assert!(!text.contains("Planned operations"));
        assert!(!text.contains("Breathing overrides share one pulse"));
        assert!(preset_operations(&app.config.presets["pulse"],0,0).unwrap().iter().any(|op|matches!(op, crate::backend::CliCommand::SetPerKeyLighting{keys} if keys.iter().any(|k|k.breathing && k.red==255 && k.green==96))));
        assert!(text.lines().any(|label| label == "Apply"));
        assert!(app.receiver.is_none());

        let mut dirty = app.config.presets["pulse"].clone();
        dirty.name = "edited".into();
        app.lighting_preset_editor
            .drafts
            .insert("pulse".into(), dirty);
        render_lights(&egui::Context::default(), &mut app);
        assert!(app.receiver.is_none());
    }
}

#[test]
#[ignore = "manual release-mode offline egui frame measurements"]
fn layout_cost() {
    use glospace_core::presets::{Color, OuterEffect, OuterEffectSettings, PresetLighting};
    use std::time::Instant;
    let start = Instant::now();
    let mut app = app();
    let mut p = Preset::empty("Northern lights", KeyboardLayout::Iso);
    p.kind = PresetKind::Lighting;
    p.lighting = Some(PresetLighting::StaticComposition {
        keybed: Color {
            rgb: [62, 180, 255],
            brightness: 75,
        },
        outer: Color {
            rgb: [0, 255, 0],
            brightness: 75,
        },
        outer_breathing_speed: None,
        outer_palette: None,
        outer_effect: Some(OuterEffectSettings {
            effect: OuterEffect::DigitalTimes,
            speed: 75,
        }),
        keys: BTreeMap::new(),
    });
    app.config.insert_preset("lights", p).unwrap();
    app.saved_config = Some(app.config.clone());
    app.lighting_preset_editor.selected = "lights".into();
    app.observe_hardware("fixture", (0, 0), true);
    let ctx = egui::Context::default();
    for page in [0, 1, 2] {
        let mut elapsed = Vec::new();
        for n in 0..110 {
            let before = Instant::now();
            let out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1050., 700.),
                    )),
                    time: Some(n as f64 / 30.),
                    ..Default::default()
                },
                |ui| match page {
                    0 => app.overview_ui(ui),
                    1 => app.lighting_ui(ui),
                    _ => app.performance_ui(ui),
                },
            );
            std::hint::black_box(ctx.tessellate(out.shapes, out.pixels_per_point));
            if n == 0 && page == 0 {
                println!("fixture first frame {:?}", start.elapsed());
            }
            if n >= 10 {
                elapsed.push(before.elapsed());
            }
        }
        elapsed.sort();
        println!("page {page} median {:?} p95 {:?}", elapsed[50], elapsed[94]);
    }
    assert!(app.receiver.is_none());
}

#[test]
fn preset_apply_uses_visible_pair_and_never_acts_on_a_transition() {
    let mut app = app();
    app.sync_editors();
    app.preset_editor.selected = "fps".into();
    render(&mut app);
    app.observe_hardware("fixture", (1, 0), true);
    assert_eq!(app.editor_context().unwrap().1, 1);
    assert_eq!(app.preset_editor.selected, "fps");
    render(&mut app);
    app.forget_connection("fixture");
    assert!(app.selected_descriptor().is_none() && app.receiver.is_none());
}

#[test]
fn switching_lighting_modes_retains_custom_table_and_outer_draft() {
    use glospace_core::presets::{Color, KeyOverride};
    let mut preset = Preset::empty("Fixture", KeyboardLayout::Iso);
    preset.kind = PresetKind::Lighting;
    let key = KeyOverride {
        rgb: [255, 70, 0],
        brightness: 63,
        breathing: true,
    };
    let base = Color {
        rgb: [0, 0, 180],
        brightness: 39,
    };
    preset.lighting = Some(PresetLighting::StaticComposition {
        keybed: base.clone(),
        outer: base,
        outer_breathing_speed: Some(73),
        outer_effect: None,
        outer_palette: None,
        keys: BTreeMap::from([("KeyW".into(), key)]),
    });
    let original = preset.clone();
    let ctx = egui::Context::default();
    let click = |preset: &mut Preset, label: &str| {
        let mut pos = egui::Pos2::ZERO;
        for press in [None, Some(true), Some(false)] {
            let mut input = egui::RawInput::default();
            if let Some(pressed) = press {
                input.events = vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: Default::default(),
                    },
                ];
            }
            let mut out = ctx.run_ui(input, |ui| controls::settings(ui, preset));
            out.textures_delta.clear();
            if press.is_none() {
                pos = out
                    .shapes
                    .iter()
                    .find_map(|s| match &s.shape {
                        egui::Shape::Text(t) if t.galley.text() == label => {
                            Some(t.pos + t.galley.size() * 0.5)
                        }
                        _ => None,
                    })
                    .unwrap();
            }
        }
    };
    click(&mut preset, "Individual keys");
    assert!(
        matches!(preset.lighting,Some(PresetLighting::PerKey{ref keys}) if keys["KeyW"].breathing)
    );
    click(&mut preset, "Shared effect");
    assert!(matches!(
        preset.lighting,
        Some(PresetLighting::Zones { .. })
    ));
    click(&mut preset, "Keybed + outer");
    assert_eq!(preset, original);
}

#[test]
fn editor_sources_follow_the_device_across_profiles_without_forking_library_drafts() {
    let mut app = app();
    app.sync_editors();
    app.preset_editor.selected = "fps".into();
    render(&mut app);
    app.preset_editor.drafts.get_mut("fps").unwrap().description = "my draft".into();
    app.select_editing_pair("fixture", (1, 2));
    assert_eq!(app.preset_editor.selected, "fps");
    app.preset_editor.selected = "typing".into();
    app.select_editing_pair("fixture", (0, 0));
    assert_eq!(app.preset_editor.selected, "typing");
    assert_eq!(app.preset_editor.drafts["fps"].description, "my draft");
    assert_eq!(app.preset_editor.unsaved(&app.config), 1);
}
#[test]
fn changes_revert_semantically_and_compare_against_the_new_save() {
    use glospace_core::presets::Color;
    let mut app = app();
    let mut p = Preset::empty("L", KeyboardLayout::Iso);
    p.kind = PresetKind::Lighting;
    let color = Color {
        rgb: [1, 2, 3],
        brightness: 41,
    };
    p.lighting = Some(PresetLighting::StaticComposition {
        keybed: color.clone(),
        outer: color.clone(),
        outer_effect: None,
        outer_palette: None,
        outer_breathing_speed: None,
        keys: BTreeMap::new(),
    });
    app.config.insert_preset("lights", p.clone()).unwrap();
    let editor = &mut app.lighting_preset_editor;
    editor.drafts.insert("lights".into(), p.clone());
    let dirty = |e: &Editor| e.unsaved(&app.config);
    assert_eq!(dirty(editor), 0);
    let mut draft = p.clone();
    draft.name = "Changed".into();
    assert!(!drafts::equivalent(&draft, &p));
    draft.description = "Note".into();
    draft.name = p.name.clone();
    assert!(!drafts::equivalent(&draft, &p));
    draft.description.clear();
    assert_eq!(draft, p);
    let Some(PresetLighting::StaticComposition { outer, keys, .. }) = &mut draft.lighting else {
        unreachable!()
    };
    outer.brightness = 45;
    keys.insert("KeyA".into(), color.into());
    assert!(!drafts::equivalent(&draft, &p));
    if let Some(PresetLighting::StaticComposition { keys, .. }) = &mut draft.lighting {
        keys.clear();
    }
    assert!(drafts::equivalent(&draft, &p));
    draft.name = "Saved name".into();
    editor.drafts.insert("lights".into(), draft.clone());
    assert_eq!(dirty(editor), 1);
    app.config.update_preset("lights", draft).unwrap();
    assert_eq!(editor.unsaved(&app.config), 0);
    editor.drafts.insert("lights".into(), p);
    assert_eq!(editor.unsaved(&app.config), 1);
}

#[test]
fn routine_apply_has_one_action_and_no_review_prompt() {
    let mut app = app();
    let mut p = Preset::empty("L", KeyboardLayout::Iso);
    p.kind = PresetKind::Lighting;
    p.lighting = Some(PresetLighting::Solid {
        color: glospace_core::presets::Color {
            rgb: [4, 8, 12],
            brightness: 40,
        },
    });
    app.config.insert_preset("test", p).unwrap();
    app.observe_hardware("fixture", (0, 0), true);
    app.lighting_preset_editor.selected = "test".into();
    let ctx = egui::Context::default();
    let text = render_lights(&ctx, &mut app);
    assert_eq!(text.lines().filter(|s| *s == "Apply").count(), 1);
    assert!(!text.contains("Clears all key and badge overrides."));
    for old in [
        "Confirm Apply",
        "I reviewed",
        "Preset · local only",
        "Saved locally",
        "Keep the target active",
        "No current Apply receipt",
    ] {
        assert!(!text.contains(old), "{old}");
    }
    app.lighting_preset_editor
        .drafts
        .get_mut("test")
        .unwrap()
        .description = "edit".into();
    assert!(render_lights(&ctx, &mut app).contains("Unsaved"));
    app.lighting_preset_editor
        .drafts
        .get_mut("test")
        .unwrap()
        .description
        .clear();
    assert!(!render_lights(&ctx, &mut app).contains("Unsaved"));
    assert!(app.receiver.is_none());
}

#[test]
fn observed_pair_changes_keep_both_library_sources_and_device_specific_choices() {
    let mut app = app();
    app.sync_editors();
    let mut lights = Preset::empty("Evening", KeyboardLayout::Iso);
    lights.kind = PresetKind::Lighting;
    lights.lighting = Some(PresetLighting::Off {});
    app.config.insert_preset("evening", lights).unwrap();
    let original = app.config.presets.clone();
    app.preset_editor.selected = "fps".into();
    app.lighting_preset_editor.selected = "evening".into();
    render(&mut app);
    render_lights(&egui::Context::default(), &mut app);
    app.lighting_preset_editor
        .drafts
        .get_mut("evening")
        .unwrap()
        .name = "Draft".into();
    for pair in [(0, 1), (2, 1), (2, 2)] {
        app.observe_hardware("fixture", pair, true);
        assert_eq!(app.preset_editor.selected, "fps");
        assert_eq!(app.lighting_preset_editor.selected, "evening");
    }
    app.config.ensure_device("another", KeyboardLayout::Iso);
    app.selected_device_id = Some("another".into());
    app.sync_editors();
    assert!(
        app.preset_editor.selected.is_empty() && app.lighting_preset_editor.selected.is_empty()
    );
    app.selected_device_id = Some("fixture".into());
    app.sync_editors();
    assert_eq!(app.preset_editor.selected, "fps");
    assert_eq!(app.lighting_preset_editor.selected, "evening");
    assert_eq!(app.lighting_preset_editor.drafts["evening"].name, "Draft");
    assert_eq!(app.config.presets, original);
    assert!(app.receiver.is_none() && app.save_after.is_none() && app.notice.is_none());
}

fn mapping_fixture(app: &mut GloSpaceApp) {
    let mut m = Preset::empty("Nav", KeyboardLayout::Iso);
    m.kind = PresetKind::Mapping;
    m.bindings.insert(
        "F12".into(),
        glospace_core::mapping::Action::decode([0, 0, 74, 0]),
    );
    app.config.insert_preset("map", m).unwrap();
}

#[test]
fn edit_and_debug_are_contextual_and_never_dispatch_jobs() {
    use crate::app::{
        render::{header_frame, press},
        Page,
    };
    for page in [Page::Lighting, Page::Performance, Page::Mapping] {
        let ctx = egui::Context::default();
        let mut app = app();
        app.page = page;
        app.observe_hardware("fixture", (1, 2), true);
        app.preset_editor.selected = "fps".into();
        let mut p = Preset::empty("Blue", KeyboardLayout::Iso);
        p.kind = PresetKind::Lighting;
        p.lighting = Some(PresetLighting::Matrix3 {
            color: glospace_core::presets::Color {
                rgb: [4, 8, 255],
                brightness: 41,
            },
            speed: 74,
        });
        app.config.insert_preset("blue", p).unwrap();
        app.lighting_preset_editor.selected = "blue".into();
        mapping_fixture(&mut app);
        app.mapping_editor.selected = "map".into();
        app.last_apply
            .insert("fixture".into(), "Earlier result".into());
        let before = app.config.clone();
        let frame = |app: &mut GloSpaceApp, events| header_frame(app, &ctx, 1280., events);
        let labels = frame(&mut app, vec![]);
        let find = |label: &str| {
            if label == "Debug" {
                return icon_rect(&ctx, label).center();
            }
            let hits = labels
                .iter()
                .filter(|(t, _)| t == label)
                .collect::<Vec<_>>();
            assert_eq!(hits.len(), 1, "{label} on {page:?}");
            hits[0].1
        };
        assert!(!labels.iter().any(|(t, _)| matches!(
            t.as_str(),
            "Name and layout"
                | "Earlier result"
                | "Discard draft"
                | "Save includes this mode only."
        )));
        assert!(find("Save").x < find("Apply").x);
        let click = |app: &mut GloSpaceApp, label| {
            for pressed in [true, false] {
                frame(app, press(find(label), pressed));
            }
            frame(app, vec![])
                .into_iter()
                .map(|(t, _)| t)
                .collect::<Vec<_>>()
                .join("\n")
        };
        let details = click(&mut app, "Debug");
        for text in [
            "Planned operations",
            if glospace_core::shared_solid::enabled() {
                "Earlier result"
            } else {
                "offline preview"
            },
            "active P2 / L3",
            if page == Page::Lighting {
                "effective speed 75%"
            } else if page == Page::Mapping {
                "F12 → Home"
            } else {
                "Rapid Trigger"
            },
        ] {
            assert!(details.contains(text), "{text}");
        }
        click(&mut app, "Debug");
        let edit = click(&mut app, "🖊");
        assert!(
            edit.contains("Edit preset")
                && edit.contains("Layout")
                && !edit.contains("Rename profile")
        );
        assert_eq!(app.config, before);
        assert!(app.receiver.is_none() && app.notice.is_none() && app.save_after.is_none());
    }
}

fn icon_rect(ctx: &egui::Context, label: &str) -> egui::Rect {
    ctx.data(|d| d.get_temp::<egui::Rect>(egui::Id::new(("editor-icon", label))))
        .unwrap_or_else(|| panic!("missing {label}"))
}

#[test]
fn shared_toolbar_and_footer_fit_with_and_without_presets() {
    use crate::app::Page;
    for page in [Page::Lighting, Page::Performance, Page::Mapping] {
        for (w, h, dpi) in [(456., 620., 1.), (820., 720., 1.5), (1920., 1080., 2.)] {
            let mut app = app();
            app.status.clear();
            app.page = page;
            app.observe_hardware("fixture", (0, 0), true);
            let mut light = Preset::empty("Light", KeyboardLayout::Iso);
            light.kind = PresetKind::Lighting;
            light.lighting = Some(PresetLighting::Off {});
            app.config.insert_preset("lights", light).unwrap();
            mapping_fixture(&mut app);
            let ctx = egui::Context::default();
            let mut anchor: Option<f32> = None;
            for named in [false, true] {
                if named {
                    app.lighting_preset_editor.selected = "lights".into();
                    app.mapping_editor.selected = "map".into();
                    app.preset_editor.selected = "fps".into();
                }
                let mut labels = vec![];
                for _ in 0..3 {
                    let mut input = egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(w, h),
                        )),
                        ..Default::default()
                    };
                    input
                        .viewports
                        .get_mut(&egui::ViewportId::ROOT)
                        .unwrap()
                        .native_pixels_per_point = Some(dpi);
                    let mut out = ctx.run_ui(input, |ui| app.workspace(ui));
                    out.textures_delta.clear();
                    labels = out
                        .shapes
                        .into_iter()
                        .filter_map(|s| {
                            if let egui::Shape::Text(t) = s.shape {
                                Some((t.galley.text().to_string(), t.pos + t.galley.size() * 0.5))
                            } else {
                                None
                            }
                        })
                        .collect();
                }
                let find = |s: &str| {
                    let hits = labels.iter().filter(|(l, _)| l == s).collect::<Vec<_>>();
                    assert_eq!(hits.len(), 1, "{page:?} {w} {named} {s}");
                    hits[0].1
                };
                let (area, body) = ctx
                    .data(|d| d.get_temp::<(egui::Rect, egui::Rect)>(egui::Id::new("keyboard-fit")))
                    .unwrap();
                assert!(
                    area.expand(0.5).contains_rect(body),
                    "{page:?} {w} {area:?} {body:?}"
                );
                let (content, clip) = ctx
                    .data(|d| d.get_temp::<(egui::Rect, egui::Rect)>(egui::Id::new("editor-fit")))
                    .unwrap();
                assert!(
                    (body.center().x - w / 2.).abs() < 3.,
                    "{page:?} {w} {body:?}"
                );
                if content.height() < clip.height() - 40. {
                    assert!(
                        (content.center().y - clip.center().y).abs() < 26.,
                        "{page:?} {w} {content:?} {clip:?}"
                    );
                }
                let bug = icon_rect(&ctx, "Debug");
                let save = find("Save");
                let apply = find("Apply");
                let right = (w + 1040.) / 2.;
                let edge = (w - 27.).min(right - 13.);
                assert!(
                    (bug.left() - (w - edge)).abs() < 3.
                        && apply.x > edge - 55.
                        && apply.x < edge
                        && save.x < apply.x,
                    "{w} {page:?} bug {bug:?} apply {apply:?}"
                );
                assert!(
                    (bug.center().y - apply.y).abs() < 3.
                        && (save.y - apply.y).abs() < 2.
                        && apply.y > h - 60.
                        && apply.y < h - 10.,
                    "{page:?} {w} {h} {bug:?} {apply:?}"
                );
                if let Some(y) = anchor {
                    assert!((apply.y - y).abs() < 2.);
                } else {
                    anchor = Some(apply.y);
                }
                let icons = [
                    "New preset",
                    "Delete preset",
                    if named {
                        "Duplicate current preset, including edits"
                    } else {
                        "Save profile draft as a new preset"
                    },
                    "Preset library, import and export",
                ]
                .map(|s| icon_rect(&ctx, s));
                let selector = ctx
                    .data(|d| d.get_temp::<egui::Rect>(egui::Id::new("source-rect")))
                    .unwrap();
                assert!(
                    selector.right() + if named { 38. } else { 4. } < icons[0].left(),
                    "{w} {named} {selector:?} {icons:?}"
                );
                for icon in icons {
                    assert!(
                        (icon.width() - 30.).abs() < 1. && (icon.height() - 30.).abs() < 1.,
                        "{w} {icons:?}"
                    );
                }
                for pair in icons.windows(2) {
                    assert!(
                        (pair[0].center().y - pair[1].center().y).abs() < 1.
                            && (pair[1].left() - pair[0].right() - 5.).abs() < 1.,
                        "{w} {icons:?}"
                    );
                }
                assert!(icons[3].right() <= edge + 2., "{w} {icons:?}");
                assert_eq!(
                    labels.iter().filter(|(l, _)| l == "🖊").count(),
                    usize::from(named)
                );
                for banned in [
                    "Include",
                    "Polling · all layers",
                    "Apply polling",
                    "Effective brightness",
                    "Per-key brush",
                    "Actuation enables",
                    "Advanced · solid report",
                    "Planned operations",
                    "Brighter blue",
                ] {
                    assert!(!labels.iter().any(|(l, _)| l.contains(banned)));
                }
                assert!(app.receiver.is_none());
            }
        }
    }
}

#[test]
fn ordinary_drafts_follow_device_profile_and_layer_without_touching_named_presets() {
    use glospace_core::presets::{Color, KeyOverride, OuterEffect, OuterEffectSettings};
    let mut app = app();
    app.config.ensure_device("other", KeyboardLayout::Iso);
    let initial = app.config.clone();
    let mut lighting = Editor {
        kind: PresetKind::Lighting,
        ..Editor::default()
    };
    let mut travel = Editor::default();
    let original = lighting.current(&app).unwrap();
    let mut lights = original.clone();
    lights.lighting = None;
    let cyan = Color {
        rgb: [0, 203, 255],
        brightness: 40,
    };
    lights.set_composition(cyan.clone(), cyan).unwrap();
    let Some(PresetLighting::StaticComposition {
        keys, outer_effect, ..
    }) = &mut lights.lighting
    else {
        panic!()
    };
    *outer_effect = Some(OuterEffectSettings {
        effect: OuterEffect::Wave2,
        speed: 45,
    });
    for id in ["KeyA", "Badge"] {
        keys.insert(
            id.into(),
            KeyOverride {
                rgb: [255, 0, 20],
                brightness: 65,
                breathing: true,
            },
        );
    }
    lighting.stage(&app, lights.clone());
    let mut performance = travel.current(&app).unwrap();
    assert!(performance.polling_rate_hz.is_none());
    performance.polling_rate_hz = Some(4000);
    performance.input_latency_ms = Some(8);
    travel.stage(&app, performance.clone());
    assert!(travel.profile_dirty(&app) && lighting.profile_dirty(&app));
    app.observe_hardware("fixture", (0, 1), true);
    assert_eq!(lighting.current(&app).unwrap(), original);
    let l2 = travel.current(&app).unwrap();
    assert!(travel.has_layer_draft("fixture", 0));
    assert!(!travel.has_layer_draft("fixture", 1));
    assert_eq!(l2.input_latency_ms, Some(2));
    assert_eq!(l2.polling_rate_hz, Some(4000));
    app.observe_hardware("fixture", (1, 0), true);
    assert_eq!(lighting.current(&app).unwrap(), original);
    assert!(!travel.profile_dirty(&app) && !lighting.profile_dirty(&app));
    app.selected_device_id = Some("other".into());
    assert_eq!(lighting.current(&app).unwrap(), original);
    assert_eq!(travel.current(&app).unwrap().polling_rate_hz, None);
    app.selected_device_id = Some("fixture".into());
    app.select_editing_pair("fixture", (0, 0));
    assert_eq!(travel.current(&app).unwrap(), performance);
    assert_eq!(lighting.current(&app).unwrap(), lights);
    assert_eq!(app.config.presets, initial.presets);
    let ops = preset_operations(&lights, 0, 0).unwrap();
    assert!(
        matches!(&ops[..],[crate::backend::CliCommand::SetPerKeyLighting{keys},crate::backend::CliCommand::SetWaveLighting(_)] if keys.len()==82 && keys.iter().filter(|k|k.breathing).count()==2)
    );
    lighting.create(&mut app, true).unwrap();
    assert_eq!(
        app.config.presets[&lighting.selected].lighting,
        lights.lighting
    );
    lighting.selected.clear();
    lighting.stage(&app, original);
    travel.stage(&app, travel.baseline(&app).unwrap());
    assert!(!lighting.profile_dirty(&app) && !travel.profile_dirty(&app));
    assert!(app.receiver.is_none());
}

#[test]
fn profile_polling_is_optional_and_only_successful_sends_suppress_identical_rates() {
    use crate::backend::CliCommand::*;
    let mut app = app();
    let e = Editor::default();
    let mut draft = e.current(&app).unwrap();
    let plan = |a: &GloSpaceApp, d: &Preset, p: usize, l: u8| {
        preset_operations(&a.snapshot(d, "fixture", p), p as u8, l).unwrap()
    };
    assert!(matches!(
        &plan(&app, &draft, 0, 0)[..],
        [SetInputLatency { .. }, SetActuation { .. }]
    ));
    draft.performance = None;
    draft.input_latency_ms = Some(8);
    draft.polling_rate_hz = Some(4000);
    assert!(matches!(
        &plan(&app, &draft, 0, 1)[..],
        [
            SetPollingRate {
                profile: 0,
                rate_hz: 4000
            },
            SetInputLatency { latency_ms: 8 }
        ]
    ));
    app.sent_rates.insert(("fixture".into(), 0), 4000);
    assert!(matches!(
        &plan(&app, &draft, 0, 2)[..],
        [SetInputLatency { latency_ms: 8 }]
    ));
    assert_eq!(plan(&app, &draft, 1, 2).len(), 2);
    assert_eq!(draft.polling_rate_hz, Some(4000));
    app.forget_connection("fixture");
    assert_eq!(plan(&app, &draft, 0, 0).len(), 2);
    for rate in [125, 250, 500, 1000] {
        draft.polling_rate_hz = Some(rate);
        assert!(draft.validate().is_err());
    }
}

#[test]
fn profile_actions_use_the_visible_draft_and_never_implicitly_save_or_send() {
    use crate::app::{
        render::{header_frame, press},
        Page,
    };
    for page in [Page::Lighting, Page::Performance] {
        let mut app = app();
        app.page = page;
        app.devices[0].path = "fixture://board".into();
        app.observe_hardware("fixture", (0, 0), true);
        let mut editor = Editor::default();
        if page == Page::Lighting {
            editor.kind = PresetKind::Lighting;
        }
        let mut draft = editor.current(&app).unwrap();
        if page == Page::Lighting {
            draft.lighting = Some(PresetLighting::Rainbow {
                brightness: 40,
                speed: 50,
            });
        } else {
            draft.polling_rate_hz = Some(4000);
            draft.performance = None;
            draft.input_latency_ms = Some(8);
        }
        editor.stage(&app, draft.clone());
        if page == Page::Lighting {
            app.lighting_preset_editor = editor;
        } else {
            app.preset_editor = editor;
        }
        let original = app.config.clone();
        let ctx = egui::Context::default();
        let render = |app: &mut GloSpaceApp, events| header_frame(app, &ctx, 1100., events);
        let labels = render(&mut app, vec![]);
        assert!(labels.iter().any(|(s, _)| s.starts_with("Unsaved")));
        let at = labels.iter().find(|(s, _)| s == "Apply").unwrap().1;
        assert!(app.notice.is_none());
        for down in [true, false] {
            render(&mut app, press(at, down));
        }
        assert_eq!(app.config, original);
        if glospace_core::MANUAL_CONFIGURATION {
            assert!(
                app.notice
                    .as_ref()
                    .is_some_and(|n| n.text.starts_with("Simulated")),
                "{}",
                app.status
            );
            assert_eq!(
                app.sent_rates.get(&("fixture".into(), 0)).copied(),
                draft.polling_rate_hz
            );
        } else {
            assert!(app.notice.is_none() && app.receiver.is_none() && app.sent_rates.is_empty());
            assert_eq!(
                ctx.data(|d| d.get_temp::<bool>(egui::Id::new("apply-enabled"))),
                Some(false)
            );
        }
        // Exercise the same pure persistence boundary as Save, without live files.
        draft
            .save_to_profile(app.config.device_mut("fixture").unwrap())
            .unwrap();
        let editor = if page == Page::Lighting {
            &app.lighting_preset_editor
        } else {
            &app.preset_editor
        };
        let mut saved = editor.baseline(&app).unwrap();
        if draft.polling_rate_hz.is_some() {
            saved.polling_rate_hz = Some(
                app.config
                    .device("fixture")
                    .unwrap()
                    .profile()
                    .polling_rate_hz,
            );
        }
        assert_eq!(saved, draft);
        assert_eq!(app.config.presets, original.presets);
    }
}

#[test]
fn partial_presets_follow_saved_polling_without_adding_operations_until_edited() {
    use crate::app::{
        render::{header_frame, press},
        Page,
    };
    let mut app = app();
    app.page = Page::Performance;
    let device = app.config.device_mut("fixture").unwrap();
    device.profiles[0].polling_rate_hz = 2000;
    device.profiles[1].polling_rate_hz = 4000;
    let mut partial = Preset::empty("Only latency", KeyboardLayout::Iso);
    partial.input_latency_ms = Some(8);
    app.config
        .insert_preset("latency", partial.clone())
        .unwrap();
    app.preset_editor.selected = "latency".into();
    let ctx = egui::Context::default();
    let frame = |app: &mut GloSpaceApp, events| header_frame(app, &ctx, 1280., events);
    for (p, l, hz) in [(0, 0, 2000u32), (1, 0, 4000), (1, 2, 4000), (0, 2, 2000)] {
        app.observe_hardware("fixture", (p, l), true);
        for _ in 0..3 {
            let labels = frame(&mut app, vec![]);
            assert!(!labels
                .iter()
                .any(|(s, _)| s == "Include" || s == "Key travel"));
            assert!(labels.iter().any(|(s, _)| s == "Polling rate"));
            assert_eq!(
                ctx.data(|d| d.get_temp::<Option<u32>>(egui::Id::new("shown-rate"))),
                Some(Some(hz))
            );
            assert_eq!(app.preset_editor.current(&app).unwrap(), partial);
        }
    }
    let click = |app: &mut GloSpaceApp, label: &str| {
        let pos = frame(app, vec![])
            .into_iter()
            .find(|(t, _)| t == label)
            .unwrap()
            .1;
        for down in [true, false] {
            frame(app, press(pos, down));
        }
    };
    click(&mut app, "4000 Hz");
    let draft = app.preset_editor.current(&app).unwrap();
    assert_eq!(draft.polling_rate_hz, Some(4000));
    assert!(draft.performance.is_none());
    click(&mut app, "2000 Hz");
    assert_eq!(app.preset_editor.current(&app).unwrap(), partial);
    click(&mut app, "Rapid Trigger");
    let updated = app.preset_editor.current(&app).unwrap();
    assert!(updated.performance.is_some() && updated.polling_rate_hz.is_none());
    assert_eq!(updated.input_latency_ms, Some(8));
    assert_eq!(app.config.presets["latency"], partial);
    assert!(app.receiver.is_none());
}

#[test]
fn apply_feedback_requires_complete_success_and_belongs_to_the_original_context() {
    use crate::app::{
        render::header_frame,
        state::{ApplyFeedback, PendingTarget},
        JobFinished, JobValue, Page,
    };
    for page in [Page::Lighting, Page::Performance] {
        for case in ["success", "failed", "switched", "edited", "disconnected"] {
            let mut app = app();
            app.page = page;
            app.observe_hardware("fixture", (0, 0), true);
            let ctx = egui::Context::default();
            let button = |app: &mut GloSpaceApp| {
                header_frame(app, &ctx, 1250., vec![])
                    .into_iter()
                    .find(|(s, _)| matches!(s.as_str(), "Apply" | "Applying" | "Applied"))
                    .unwrap()
                    .0
            };
            assert_eq!(button(&mut app), "Apply");
            let owner = ctx
                .data(|d| d.get_temp(egui::Id::new("apply-owner")))
                .unwrap();
            app.pending_target = Some(PendingTarget {
                solid: None,
                submission: None,
                id: "fixture".into(),
                path: "/not-a-device".into(),
                connection: 0,
                polling: None,
                receipt: Some("P1 / L1".into()),
            });
            let (send, recv) = std::sync::mpsc::channel();
            app.receiver = Some(recv);
            app.apply_feedback = Some(ApplyFeedback::Applying(owner));
            assert_eq!(button(&mut app), "Applying");
            assert_eq!(
                ctx.data(|d| d.get_temp::<bool>(egui::Id::new("apply-enabled"))),
                Some(false)
            );
            match case {
                "switched" => app.observe_hardware("fixture", (1, 2), true),
                "edited" => app.revision += 1,
                "disconnected" => {
                    app.forget_connection("fixture");
                    app.selected_device_id = Some("fixture".into());
                    app.page = page;
                }
                _ => {}
            }
            send.send(JobFinished {
                effect: JobEffect::Tool,
                result: if case == "failed" {
                    Err("partial after 1 operation".into())
                } else {
                    Ok(JobValue::Message("complete".into()))
                },
            })
            .unwrap();
            app.poll_job(&ctx);
            if case == "success" {
                assert_eq!(button(&mut app), "Applied");
                app.apply_feedback = Some(ApplyFeedback::Applied(owner, std::time::Instant::now()));
            } else if case == "failed" {
                assert!(app.last_apply["fixture"].contains("partial after 1 operation"));
                assert!(!app.status.contains("1 operation"));
            }
            assert_eq!(button(&mut app), "Apply", "{page:?} {case}");
        }
    }
}

#[test]
fn copy_to_inactive_layer_creates_only_a_local_draft() {
    let mut app = app();
    app.observe_hardware("fixture", (0, 0), true);
    app.select_editing_pair("fixture", (0, 2));
    let before = app.config.clone();
    let mut editor = Editor {
        selected: "fps".into(),
        ..Default::default()
    };
    editor.copy_to_context(&mut app).unwrap();
    assert!(editor.selected.is_empty() && editor.profile_dirty(&app));
    assert_eq!(
        editor.current(&app).unwrap().performance,
        before.presets["fps"].performance
    );
    editor.selected = "typing".into();
    assert!(editor.copy_to_context(&mut app).is_err());
    assert_eq!(app.config, before);
    assert!(app.receiver.is_none() && app.last_apply.is_empty());
}

#[test]
fn completion_records_captured_pair_only_after_full_success_and_keeps_drafts() {
    use crate::app::{
        state::{PendingTarget, Submission},
        JobFinished, JobValue,
    };
    let dir = std::env::temp_dir().join(format!(
        "glospace-completion-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("profiles.json");
    for case in [
        "success",
        "partial",
        "conflict",
        "stale",
        "newer edits",
        "library",
    ] {
        let mut app = app();
        app.config_path = path.clone();
        let initial = app.config.clone();
        initial.save(&path).unwrap();
        app.observe_hardware("fixture", (0, 0), true);
        let mut editor = Editor {
            kind: PresetKind::Lighting,
            ..Default::default()
        };
        let mut draft = editor.current(&app).unwrap();
        draft.lighting = Some(PresetLighting::Rainbow {
            brightness: 95,
            speed: 30,
        });
        editor.stage(&app, draft.clone());
        app.lighting_preset_editor = editor;
        let library = case == "library";
        let sent = if library {
            initial.presets["fps"].clone()
        } else {
            draft.clone()
        };
        app.pending_target = Some(PendingTarget {
            solid: None,
            id: "fixture".into(),
            path: "/not-a-device".into(),
            connection: 0,
            receipt: Some("P1/L1".into()),
            polling: sent.polling_rate_hz.map(|hz| (0, hz)),
            submission: Some(Submission {
                profile: 0,
                layer: 0,
                preset: sent.clone(),
                from_profile: !library,
            }),
        });
        if case == "newer edits" {
            draft.lighting = Some(PresetLighting::Off {});
            let mut editor = std::mem::take(&mut app.lighting_preset_editor);
            editor.stage(&app, draft.clone());
            app.lighting_preset_editor = editor;
        }
        if case == "conflict" {
            let mut newer = initial.clone();
            newer.preferences.compact = true;
            newer.save(&path).unwrap();
        }
        if case == "stale" {
            app.forget_connection("fixture");
        }
        app.observe_hardware("fixture", (1, 1), true);
        let (sender, receiver) = std::sync::mpsc::channel();
        app.receiver = Some(receiver);
        sender
            .send(JobFinished {
                effect: JobEffect::Tool,
                result: if case == "partial" {
                    Err("partial".into())
                } else {
                    Ok(JobValue::Message("done".into()))
                },
            })
            .unwrap();
        app.poll_job(&egui::Context::default());
        let disk = AppConfig::load(&path).unwrap();
        assert_eq!(disk.presets, initial.presets);
        let device = &disk.devices["fixture"];
        let profile = &device.profiles[0];
        assert_eq!(
            profile.layers[1],
            initial.devices["fixture"].profiles[0].layers[1]
        );
        assert!(device.profiles[1].layers[1].lighting.is_none());
        if case == "conflict" {
            assert!(
                app.save_failed && disk.preferences.compact && app.status.contains("not saved")
            );
        }
        if matches!(case, "partial" | "conflict" | "stale") {
            assert_eq!(disk.devices, initial.devices);
            continue;
        }
        assert_eq!(app.editor_context().unwrap(), ("fixture".to_string(), 1, 1));
        app.select_editing_pair("fixture", (0, 0));
        if library {
            assert_eq!(
                Preset::workspace_draft(PresetKind::Performance, profile, 0)
                    .unwrap()
                    .performance,
                sent.performance
            );
            assert!(profile.layers[0].lighting.is_none());
        } else {
            assert_eq!(profile.layers[0].lighting, sent.lighting);
        }
        assert_eq!(app.lighting_preset_editor.current(&app).unwrap(), draft);
        assert_eq!(
            app.lighting_preset_editor.profile_dirty(&app),
            case != "success"
        );
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn inactive_layer_uses_profile_scope_only_for_rate_alone_and_clears_old_receipts() {
    use crate::app::{render::header_frame, Page};
    let mut app = app();
    app.page = Page::Performance;
    app.observe_hardware("fixture", (0, 0), true);
    app.select_editing_pair("fixture", (0, 1));
    let mut rate = Preset::empty("Rate", KeyboardLayout::Iso);
    rate.polling_rate_hz = Some(4000);
    app.config.insert_preset("rate", rate.clone()).unwrap();
    app.preset_editor.selected = "rate".into();
    let ctx = egui::Context::default();
    let enabled = |app: &mut GloSpaceApp| {
        header_frame(app, &ctx, 1250., vec![]);
        ctx.data(|d| d.get_temp::<bool>(egui::Id::new("apply-enabled")))
            .unwrap()
    };
    assert_eq!(enabled(&mut app), glospace_core::MANUAL_CONFIGURATION);
    let mut mixed = rate.clone();
    mixed.input_latency_ms = Some(2);
    app.preset_editor.drafts.insert("rate".into(), mixed);
    assert!(!enabled(&mut app));
    app.preset_editor.drafts.insert("rate".into(), rate);
    app.sent_rates.insert(("fixture".into(), 0), 4000);
    assert!(!enabled(&mut app));
    app.observe_hardware("fixture", (1, 1), true);
    app.select_editing_pair("fixture", (0, 1));
    assert!(!enabled(&mut app));
    app.observe_hardware("fixture", (0, 1), true);
    assert_eq!(enabled(&mut app), glospace_core::MANUAL_CONFIGURATION);
    assert!(app.receiver.is_none() && app.last_apply.is_empty());
}

#[test]
fn mapping_editor_selects_assigns_isolates_layers_and_reverts_without_dispatch() {
    use crate::app::{
        render::{header_frame, press},
        Page,
    };
    let mut app = app();
    let ctx = egui::Context::default();
    app.page = Page::Mapping;
    app.observe_hardware("fixture", (0, 0), true);
    let click = |app: &mut GloSpaceApp, label: &str| {
        for _ in 0..3 {
            header_frame(app, &ctx, 1280., vec![]);
        }
        let frame = header_frame(app, &ctx, 1280., vec![]);
        let pos = frame
            .iter()
            .find(|(t, _)| t == label)
            .unwrap_or_else(|| panic!("missing {label} {frame:?}"))
            .1;
        for down in [true, false] {
            header_frame(app, &ctx, 1280., press(pos, down));
        }
        header_frame(app, &ctx, 1280., vec![]);
    };
    click(&mut app, "F12");
    click(&mut app, "Home");
    assert_eq!(
        app.mapping_editor.current(&app).unwrap().bindings["F12"].label(),
        "Home"
    );
    assert!(app.mapping_editor.profile_dirty(&app));
    assert_eq!(
        ctx.data(|d| d.get_temp::<bool>(egui::Id::new("apply-enabled"))),
        Some(false)
    );
    app.select_editing_pair("fixture", (0, 1));
    assert!(app
        .mapping_editor
        .current(&app)
        .unwrap()
        .bindings
        .is_empty());
    assert!(!app.mapping_editor.profile_dirty(&app));
    app.select_editing_pair("fixture", (0, 0));
    click(&mut app, "Remove binding");
    assert!(!app.mapping_editor.profile_dirty(&app));
    assert!(app.receiver.is_none() && app.last_apply.is_empty() && app.save_after.is_none());
}

#[test]
fn mapping_copy_merges_into_inactive_draft_and_never_replaces_opaque_bindings() {
    use glospace_core::mapping::Action;
    for key in ["F12", "KeyA"] {
        let mut app = app();
        mapping_fixture(&mut app);
        app.observe_hardware("fixture", (0, 0), true);
        app.select_editing_pair("fixture", (2, 1));
        let unknown = Action::Opaque {
            bytes: [9, 0, 8, 0],
        };
        app.config.device_mut("fixture").unwrap().profiles[2].layers[1]
            .bindings
            .insert(key.into(), unknown);
        let before = app.config.clone();
        let mut editor = Editor {
            kind: PresetKind::Mapping,
            selected: "map".into(),
            ..Default::default()
        };
        let result = editor.copy_to_context(&mut app);
        if key == "F12" {
            assert!(result.is_err() && !editor.profile_dirty(&app));
        } else {
            result.unwrap();
            let draft = editor.current(&app).unwrap();
            assert_eq!(draft.bindings[key], unknown);
            assert_eq!(draft.bindings["F12"].label(), "Home");
            assert!(editor.profile_dirty(&app));
        }
        assert_eq!(app.config, before);
        assert!(app.receiver.is_none() && app.last_apply.is_empty());
    }
}

#[test]
fn assign_saved_macro_to_mapping_draft_without_a_sender() {
    use crate::app::{
        render::{header_frame, press},
        Page,
    };
    use glospace_core::{
        macros::{Event, MacroId, Mode, Sequence},
        mapping::Action,
    };
    let mut app = app();
    let id = MacroId::fresh();
    let seq = Sequence {
        name: "Jump".into(),
        events: [true, false]
            .map(|press| Event {
                input: Action::decode([0, 0, 44, 0]),
                press,
                delay_ms: 20,
            })
            .to_vec(),
    };
    app.config.save_macro(id, seq, None).unwrap();
    app.page = Page::Mapping;
    app.observe_hardware("fixture", (0, 0), true);
    let before = app.config.clone();
    let ctx = egui::Context::default();
    for label in ["F12", "Macros…", "While held", "Jump"] {
        for _ in 0..3 {
            header_frame(&mut app, &ctx, 1280., vec![]);
        }
        let frame = header_frame(&mut app, &ctx, 1280., vec![]);
        let pos = frame
            .iter()
            .find(|(t, _)| t == label)
            .unwrap_or_else(|| panic!("missing {label} {frame:?}"))
            .1;
        for down in [true, false] {
            header_frame(&mut app, &ctx, 1280., press(pos, down));
        }
    }
    let draft = app.mapping_editor.current(&app).unwrap();
    assert_eq!(
        draft.bindings["F12"],
        Action::Macro {
            id,
            mode: Mode::Held
        }
    );
    assert!(app.draft_references(id));
    assert!(preset_operations(&draft, 0, 0).is_err());
    assert_eq!(
        ctx.data(|d| d.get_temp::<bool>(egui::Id::new("apply-enabled"))),
        Some(false)
    );
    assert_eq!(before, app.config);
    assert!(app.receiver.is_none() && app.save_after.is_none());
}

#[test]
fn mapping_advanced_tabs_assign_and_edit_only_the_local_selection() {
    use crate::app::{
        render::{header_frame, press},
        Page,
    };
    use glospace_core::mapping::{advanced::ToggleStyle, Action};
    let mut app = app();
    let ctx = egui::Context::default();
    app.page = Page::Mapping;
    app.observe_hardware("fixture", (0, 0), true);
    let before = app.config.clone();
    let click = |app: &mut GloSpaceApp, label: &str| {
        for _ in 0..3 {
            header_frame(app, &ctx, 1280., vec![]);
        }
        let frame = header_frame(app, &ctx, 1280., vec![]);
        let pos = frame
            .iter()
            .find(|(t, _)| t == label)
            .unwrap_or_else(|| panic!("{label} missing"))
            .1;
        for down in [true, false] {
            header_frame(app, &ctx, 1280., press(pos, down));
        }
        header_frame(app, &ctx, 1280., vec![]);
    };
    click(&mut app, "F12");
    click(&mut app, "Mod Tap");
    assert!(!app.mapping_editor.profile_dirty(&app));
    click(&mut app, "Assign Mod Tap");
    let mod_tap = Action::ModTap {
        tap: 69,
        hold: 224,
        timeout_ms: 200,
    };
    assert_eq!(
        app.mapping_editor.current(&app).unwrap().bindings["F12"],
        mod_tap
    );
    click(&mut app, "Toggle");
    click(&mut app, "Retrigger");
    assert_eq!(
        app.mapping_editor.current(&app).unwrap().bindings["F12"],
        mod_tap
    );
    click(&mut app, "Assign Toggle");
    assert_eq!(
        app.mapping_editor.current(&app).unwrap().bindings["F12"],
        Action::Toggle {
            usage: 69,
            style: ToggleStyle::Retrigger
        }
    );
    click(&mut app, "Hold");
    let draft = app.mapping_editor.current(&app).unwrap();
    assert_eq!(
        draft.bindings["F12"],
        Action::Toggle {
            usage: 69,
            style: ToggleStyle::Hold
        }
    );
    assert!(preset_operations(&draft, 0, 0).is_err());
    assert_eq!(
        ctx.data(|d| d.get_temp::<bool>(egui::Id::new("apply-enabled"))),
        Some(false)
    );
    app.select_editing_pair("fixture", (0, 1));
    assert!(app
        .mapping_editor
        .current(&app)
        .unwrap()
        .bindings
        .is_empty());
    app.select_editing_pair("fixture", (0, 0));
    assert_eq!(app.mapping_editor.current(&app).unwrap(), draft);
    click(&mut app, "Dynamic Keystrokes");
    assert_eq!(app.mapping_editor.current(&app).unwrap(), draft);
    click(&mut app, "Assign DKS");
    click(&mut app, "Continuous");
    let dks = app.mapping_editor.current(&app).unwrap();
    assert_eq!(
        dks.bindings["F12"],
        Action::Dks {
            threshold_hundredths: 150,
            stages: [
                Some(glospace_core::mapping::advanced::Stroke {
                    usage: 69,
                    continuous: true
                }),
                None,
                None,
                None
            ],
        }
    );
    let planned = glospace_core::presets::preset_plan(&dks, 0, 0).unwrap();
    assert!(planned
        .descriptions()
        .join(" ")
        .contains("continuous / preserve record"));
    assert!(planned.into_operations().is_err());
    assert_eq!(
        ctx.data(|d| d.get_temp::<bool>(egui::Id::new("apply-enabled"))),
        Some(false)
    );
    click(&mut app, "Remove binding");
    assert!(!app.mapping_editor.profile_dirty(&app));
    assert_eq!(app.config, before);
    assert!(app.receiver.is_none() && app.last_apply.is_empty());
}

#[test]
fn saved_advanced_ownership_blocks_only_overlapping_manual_performance() {
    use crate::app::{render::header_frame, Page};
    let mut app = app();
    app.page = Page::Performance;
    app.observe_hardware("fixture", (0, 0), true);
    app.config
        .device_mut("fixture")
        .unwrap()
        .layer_mut()
        .bindings
        .insert(
            "KeyW".into(),
            glospace_core::mapping::Action::ModTap {
                tap: 4,
                hold: 225,
                timeout_ms: 200,
            },
        );
    app.saved_config = Some(app.config.clone());
    app.preset_editor.selected = "fps".into();
    let ctx = egui::Context::default();
    let enabled = |app: &mut GloSpaceApp| {
        header_frame(app, &ctx, 1250., vec![]);
        ctx.data(|d| d.get_temp::<bool>(egui::Id::new("apply-enabled")))
            .unwrap()
    };
    assert!(!enabled(&mut app));
    let draft = app.preset_editor.drafts.get_mut("fps").unwrap();
    let Some(glospace_core::presets::PerformanceScope::PerKey { keys }) = &mut draft.performance
    else {
        panic!()
    };
    keys.remove("KeyW");
    assert_eq!(enabled(&mut app), glospace_core::MANUAL_CONFIGURATION);
    assert!(app.receiver.is_none());
}

#[test]
fn shared_menu_solid_is_one_preserving_report_even_for_an_unsaved_draft() {
    use glospace_core::planner::{shared_solid, Planner};
    use glospace_core::presets::{apply_preset, Color};
    let app = app();
    let mut draft = Preset::empty("Light", KeyboardLayout::Iso);
    draft.kind = PresetKind::Lighting;
    let color = Color {
        rgb: [0x12, 0x34, 0xff],
        brightness: 40,
    };
    let choice = controls::options_for(color.clone(), 90)
        .into_iter()
        .find(|(label, _)| *label == "Solid")
        .unwrap()
        .1;
    let planner = Planner::new(&app.config, "fixture", (0, 0)).unwrap();
    draft.lighting = Some(choice);
    let ops = planner.review(&draft).unwrap().into_manual().unwrap();
    planner.check_manual(&ops).unwrap();
    let base = shared_solid(&ops).unwrap().unwrap();
    assert_eq!(
        &base.payload()[..9],
        &[7, 7, 10, 8, 9, 0x12, 0x34, 0xff, 0x91]
    );
    assert!(base.payload()[9..].iter().all(|&b| b == 0));
    if !glospace_core::shared_solid_enabled() {
        assert_eq!(
            apply_preset(&app.config, &draft, &app.devices[0], 0, 0, &mut |_| {}).unwrap_err(),
            glospace_core::OBSERVATION_ONLY
        );
    }
    draft.lighting = Some(PresetLighting::Solid { color });
    let destructive = planner.review(&draft).unwrap().into_manual().unwrap();
    assert!(shared_solid(&destructive).unwrap().is_none());
    assert!(app.receiver.is_none());
}
