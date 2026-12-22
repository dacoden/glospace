// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::{
    model::{AppConfig, KeyboardLayout},
    HardwareOperation,
};
use std::{cell::Cell, collections::BTreeMap};

fn performance() -> Performance {
    Performance {
        actuation_mm: 1.2,
        deadzone_mm: 3.7,
        rapid_trigger: Some(Trigger {
            press_mm: 0.3,
            release_mm: 0.4,
        }),
    }
}

#[test]
fn starters_only_request_performance_and_never_map_themselves() {
    let config = AppConfig::default();
    assert_eq!(config.presets.len(), 5);
    assert!(config.preset_assignments.is_empty());
    for preset in config.presets.values() {
        preset.validate().unwrap();
        let operations = preset_operations(preset, 2, 1).unwrap();
        assert!(operations.len() >= 2);
        assert!(operations.iter().all(|op| matches!(
            op,
            HardwareOperation::SetActuation {
                profile: 2,
                layer: 1,
                ..
            } | HardwareOperation::SetRapidTrigger {
                profile: 2,
                layer: 1,
                ..
            } | HardwareOperation::SetInputLatency { latency_ms: 2 }
        )));
    }
    assert!(
        preset_operations(&Preset::empty("Empty", KeyboardLayout::Iso), 0, 0)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn selective_plans_validate_all_scopes_and_layout_keys() {
    let mut preset = Preset::empty("Keys", KeyboardLayout::Iso);
    preset.performance = Some(PerformanceScope::PerKey {
        keys: BTreeMap::from([("Enter".into(), performance())]),
    });
    let mut lights = Preset::empty("Lighting", KeyboardLayout::Iso);
    lights.kind = PresetKind::Lighting;
    lights.lighting = Some(PresetLighting::PerKey {
        keys: BTreeMap::from([(
            "Enter".into(),
            Color {
                rgb: [1, 2, 3],
                brightness: 40,
            }
            .into(),
        )]),
    });
    for (layout, physical_key) in [(KeyboardLayout::Iso, 80), (KeyboardLayout::Ansi, 81)] {
        preset.layout = layout;
        lights.layout = layout;
        for profile in 0..3 {
            for layer in 0..3 {
                let operations = preset_operations(&preset, profile, layer).unwrap();
                assert_eq!(operations.len(), 1);
                assert!(
                    matches!(operations[0], HardwareOperation::SetRapidTrigger { profile: p, layer: l, physical_key_id: Some(k), .. } if (p,l,k) == (profile,layer,physical_key))
                );
                let light_operations = preset_operations(&lights, profile, layer).unwrap();
                let HardwareOperation::SetPerKeyLighting { keys } = &light_operations[0] else {
                    panic!()
                };
                assert_eq!(keys[0].physical_key_id, physical_key);
            }
        }
    }
    preset.performance = Some(PerformanceScope::PerKey {
        keys: BTreeMap::from([("Hashtag".into(), performance())]),
    });
    assert!(preset.validate().unwrap_err().contains("Unknown ANSI"));
    preset.layout = KeyboardLayout::Iso;
    preset.validate().unwrap();
    assert!(preset_operations(&preset, 3, 0).is_err());
    assert!(preset_operations(&preset, 0, 3).is_err());
}

#[test]
fn invalid_values_are_rejected_not_normalized() {
    let base = AppConfig::default().presets["fps"].clone();
    for hz in [0, 125, 250, 500, 1000, 16000] {
        let mut preset = base.clone();
        preset.polling_rate_hz = Some(hz);
        assert!(preset.validate().is_err());
        assert_eq!(preset.polling_rate_hz, Some(hz));
    }
    for hz in [2000, 4000, 8000] {
        let mut p = base.clone();
        p.polling_rate_hz = Some(hz);
        p.validate().unwrap();
    }
    for ms in [0, 2, 8, 16] {
        let mut p = base.clone();
        p.input_latency_ms = Some(ms);
        p.validate().unwrap();
    }
    for ms in [1, 3, 17] {
        let mut p = base.clone();
        p.input_latency_ms = Some(ms);
        assert!(p.validate().is_err());
    }
    for value in [f32::NAN, f32::INFINITY, 0.0, 3.8] {
        let mut p = base.clone();
        p.performance = Some(PerformanceScope::All {
            settings: Performance {
                actuation_mm: value,
                ..performance()
            },
        });
        assert!(p.validate().is_err());
    }
    let mut p = Preset::empty("Lighting validation", KeyboardLayout::Iso);
    p.kind = PresetKind::Lighting;
    p.lighting = Some(PresetLighting::Solid {
        color: Color {
            rgb: [0; 3],
            brightness: 101,
        },
    });
    assert!(p.validate().is_err());
    p.lighting = Some(PresetLighting::PerKey {
        keys: BTreeMap::new(),
    });
    assert!(p.validate().is_err());
    p.lighting = None;
    p.kind = PresetKind::Performance;
    p.performance = Some(PerformanceScope::PerKey {
        keys: BTreeMap::new(),
    });
    assert!(p.validate().is_err());
}

#[test]
fn import_export_round_trip_and_refuse_overwrite() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("preset.json");
    let mut preset = AppConfig::default().presets["fps"].clone();
    preset.polling_rate_hz = Some(4000);
    preset.input_latency_ms = Some(2);
    preset.export(&path).unwrap();
    assert_eq!(Preset::import(&path).unwrap(), preset);
    let original = std::fs::read(&path).unwrap();
    preset.name = "Changed".into();
    assert!(preset.export(&path).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), original);
}

#[test]
fn malformed_incompatible_ambiguous_and_future_imports_fail() {
    let json = AppConfig::default().presets["fps"].to_json().unwrap();
    for bad in [
        "null".into(),
        "{}".into(),
        "{broken".into(),
        json.replace("\"version\": 2", "\"version\": 99"),
        json.replace("gmmk3-pro-he-75-wired", "another-keyboard"),
        json.replace(
            "\"kind\": \"performance\"",
            "\"kind\": \"performance\", \"polling_rate_hz\": 1000",
        ),
        json.replace("\"actuation_mm\": 1.0", "\"actuation_mm\": 999.0"),
        json.replace("\"press_mm\": 0.3", "\"press_mmm\": 0.3"),
        json.replace("\"description\":", "\"unexpected\":true,\"description\":"),
        " ".repeat(1024 * 1024 + 1),
    ] {
        assert!(
            Preset::from_json(&bad).is_err(),
            "Unexpectedly accepted: {}",
            &bad[..bad.len().min(300)]
        );
    }
    let mut p = Preset::empty("Duplicate", KeyboardLayout::Iso);
    p.kind = PresetKind::Lighting;
    p.lighting = Some(PresetLighting::PerKey {
        keys: BTreeMap::from([(
            "KeyA".into(),
            Color {
                rgb: [0; 3],
                brightness: 1,
            }
            .into(),
        )]),
    });
    let json = p.to_json().unwrap().replace(
        "\"KeyA\": {",
        "\"KeyA\": {\"rgb\":[1,2,3],\"brightness\":5}, \"KeyA\": {",
    );
    assert!(Preset::from_json(&json).is_err());
}

#[test]
fn management_mapping_and_deletion_preserve_hardware_drafts() {
    let mut config = AppConfig::default();
    config.ensure_device("device", KeyboardLayout::Iso);
    let original = config.devices.clone();
    config.duplicate_preset("fps", "custom", "Custom").unwrap();
    assert!(config
        .duplicate_preset("fps", "custom", "Duplicate")
        .is_err());
    config.assign_preset("device", 0, "custom", 2).unwrap();
    config.rename_preset("custom", "Renamed").unwrap();
    assert_eq!(
        config.assigned_preset("device", 0, 2).unwrap().1.name,
        "Renamed"
    );
    assert!(config.assigned_preset("device", 0, 0).is_none());
    assert!(config.delete_preset("custom").is_err());
    assert!(config.assign_preset("unknown", 0, "custom", 0).is_err());
    assert!(config.assign_preset("device", 0, "unknown", 0).is_err());
    let mut p = config.presets["custom"].clone();
    p.layout = KeyboardLayout::Ansi;
    assert!(config.update_preset("custom", p).is_err());
    config.assign_preset("device", 0, "typing", 0).unwrap();
    assert_eq!(config.assigned_preset("device", 0, 0).unwrap().0, "typing");
    config.delete_preset("custom").unwrap();
    config.unassign_preset("device", 0).unwrap();
    assert!(config.preset_assignments.is_empty());
    assert_eq!(config.devices, original);
    for id in ["fps", "moba", "mmo", "gaming", "typing"] {
        config.delete_preset(id).unwrap();
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("profiles.json");
    config.save(&path).unwrap();
    assert!(
        AppConfig::load(&path).unwrap().presets.is_empty(),
        "Deleted starters must not be reinserted"
    );
}

#[test]
fn version_two_migration_preserves_all_devices_and_file_until_saved() {
    let mut old = AppConfig::default();
    let device = old.ensure_device("device", KeyboardLayout::Iso);
    device.selected_profile = 2;
    device.selected_layer = 1;
    device.profiles[1].lighting.palette.color = [1, 2, 3];
    device.profiles[2].layers[1].actuation_mm = 2.7;
    let mut value = serde_json::to_value(&old).unwrap();
    value["version"] = 2.into();
    value.as_object_mut().unwrap().remove("presets");
    value.as_object_mut().unwrap().remove("preset_assignments");
    let text = serde_json::to_string(&value).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("profiles.json");
    std::fs::write(&path, &text).unwrap();
    let migrated = AppConfig::load(&path).unwrap();
    assert_eq!(migrated.version, crate::model::CONFIG_VERSION);
    assert_eq!(migrated.devices, old.devices);
    assert_eq!(migrated.presets.len(), 5);
    assert!(migrated.preset_assignments.is_empty());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
    migrated.save_if_unchanged(&path, &migrated).unwrap();
    assert_eq!(AppConfig::load(&path).unwrap(), migrated);
}

#[test]
fn corrupt_library_or_mapping_blocks_config_and_preserves_original_file() {
    let config = AppConfig::default();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("profiles.json");
    let original = serde_json::to_string(&config).unwrap();
    for json in [
        original.replace(
            "\"kind\":\"performance\"",
            "\"kind\":\"performance\",\"polling_rate_hz\":1000",
        ),
        original.replace(
            "\"preset_assignments\":{}",
            "\"preset_assignments\":{\"unknown\":{\"0\":{\"preset_id\":\"fps\",\"layer\":0}}}",
        ),
        "{\"version\":3,\"devices\":{}}".into(),
    ] {
        std::fs::write(&path, &json).unwrap();
        assert!(AppConfig::load(&path).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), json);
    }
}

#[test]
fn mock_guard_validates_whole_batch_and_stops_on_selection_or_io_failure() {
    let writes = Cell::new(0);
    let reads = Cell::new(0);
    let valid = HardwareOperation::SetInputLatency { latency_ms: 2 };
    let invalid = HardwareOperation::SetPollingRate {
        profile: 0,
        rate_hz: 1000,
    };
    assert!(plan::guarded_apply(
        &[valid.clone(), invalid],
        (0, 0),
        || {
            reads.set(reads.get() + 1);
            Ok((0, 0))
        },
        |_| {
            writes.set(writes.get() + 1);
            Ok(())
        }
    )
    .is_err());
    assert_eq!((reads.get(), writes.get()), (0, 0));
    let operations = [valid.clone(), valid.clone(), valid];
    assert!(plan::guarded_apply(
        &operations,
        (0, 0),
        || Ok((1, 0)),
        |_| {
            writes.set(writes.get() + 1);
            Ok(())
        }
    )
    .is_err());
    assert_eq!(writes.get(), 0);
    let error = plan::guarded_apply(
        &operations,
        (0, 0),
        || {
            reads.set(reads.get() + 1);
            Ok((if reads.get() == 1 { 0 } else { 1 }, 0))
        },
        |_| {
            writes.set(writes.get() + 1);
            Ok(())
        },
    )
    .unwrap_err();
    assert!(error.contains("after 1 completed"));
    assert_eq!(writes.get(), 1);
    writes.set(0);
    assert!(plan::guarded_apply(
        &operations,
        (0, 0),
        || Err("read error".into()),
        |_| {
            writes.set(writes.get() + 1);
            Ok(())
        }
    )
    .is_err());
    assert_eq!(writes.get(), 0);
    assert!(plan::guarded_apply(
        &operations,
        (0, 0),
        || Ok((0, 0)),
        |_| {
            writes.set(writes.get() + 1);
            Err("write error".into())
        }
    )
    .is_err());
    assert_eq!(writes.get(), 1);
    writes.set(0);
    plan::guarded_apply(
        &operations,
        (0, 0),
        || Ok((0, 0)),
        |_| {
            writes.set(writes.get() + 1);
            Ok(())
        },
    )
    .unwrap();
    assert_eq!(writes.get(), 3);
}

#[test]
fn incompatible_or_invalid_apply_fails_before_device_access() {
    let mut preset = AppConfig::default().presets["fps"].clone();
    let descriptor = crate::DeviceDescriptor {
        id: "fake".into(),
        path: "/not-a-device".into(),
        name: "fake".into(),
        device_type: "keyboard".into(),
        layout: "ANSI".into(),
        vendor_id: 0x342d,
        product_id: 0xe3f0,
    };
    assert!(apply_preset(
        &AppConfig::default(),
        &preset,
        &descriptor,
        0,
        0,
        &mut |_| {}
    )
    .unwrap_err()
    .contains("mismatch"));
    preset.polling_rate_hz = Some(1000);
    assert!(apply_preset(
        &AppConfig::default(),
        &preset,
        &descriptor,
        0,
        0,
        &mut |_| {}
    )
    .unwrap_err()
    .contains("not safe"));
}

fn composition(p: &Preset) -> CompositionPreview {
    let PresetPlan::StaticComposition(view) = preset_plan(p, 0, 0).unwrap() else {
        panic!("expected preview")
    };
    view
}

#[test]
fn composition_derives_only_iso_keys_and_never_promotes_generated_colors() {
    let mut p = Preset::empty("Two colors", KeyboardLayout::Iso);
    p.kind = PresetKind::Lighting;
    let keybed = Color {
        rgb: [255, 3, 1],
        brightness: 50,
    };
    let outer = Color {
        rgb: [0, 203, 255],
        brightness: 40,
    };
    let custom = BTreeMap::from([
        ("KeyA".to_owned(), keybed.clone().into()),
        (
            "Hashtag".into(),
            Color {
                rgb: [255; 3],
                brightness: 0,
            }
            .into(),
        ),
        ("Badge".into(), outer.clone().into()),
    ]);
    p.lighting = Some(PresetLighting::PerKey {
        keys: custom.clone(),
    });
    p.set_composition(keybed.clone(), outer.clone()).unwrap();
    let preview = composition(&p);
    assert_eq!(preview.keys.len(), 81);
    assert_eq!(preview.outer_rgb, [0, 91, 114]);
    assert_eq!(preview.badge.as_ref().unwrap().rgb, [0, 81, 102]);
    assert!(!preview.keys.contains_key("Badge"));
    assert_eq!(preview.keys["KeyA"].rgb, [128, 2, 1]);
    assert!(preview.keys["KeyA"].custom);
    assert_eq!(preview.keys["KeyS"].rgb, preview.keys["KeyA"].rgb);
    assert!(!preview.keys["KeyS"].custom);
    assert_eq!(preview.keys["Hashtag"].rgb, [0; 3]);
    let json = p.to_json().unwrap();
    assert!(!json.contains("KeyS"));
    let mut restored = Preset::from_json(&json).unwrap();
    assert_eq!(restored, p);
    restored
        .set_composition(
            outer.clone(),
            Color {
                brightness: 0,
                ..outer
            },
        )
        .unwrap();
    let view = composition(&restored);
    assert_eq!(view.outer_rgb, [0; 3]);
    assert_eq!(view.keys["KeyS"].rgb, [0, 81, 102]);
    assert_eq!(view.keys["KeyA"].rgb, [128, 2, 1]);
    assert!(
        matches!(&restored.lighting,Some(PresetLighting::StaticComposition{keys,..}) if keys==&custom)
    );
    for profile in 0..3 {
        for layer in 0..3 {
            let ops = preset_operations(&restored, profile, layer).unwrap();
            let HardwareOperation::SetPerKeyLighting { keys } = &ops[1] else {
                panic!()
            };
            assert_eq!(keys.len(), 82);
            assert_eq!(keys.iter().filter(|k| k.physical_key_id == 84).count(), 1);
            assert!(!keys.iter().any(|k| k.physical_key_id == 158));
        }
    }
}

#[test]
fn composition_distinguishes_direct_overrides_from_rf_base_gain() {
    let mut p = Preset::empty("White", KeyboardLayout::Iso);
    p.kind = PresetKind::Lighting;
    let white = Color {
        rgb: [255; 3],
        brightness: 100,
    };
    for (raw, expected) in [(0, 0), (1, 18), (40, 81), (95, 180), (100, 127)] {
        p.set_composition(
            white.clone(),
            Color {
                brightness: raw,
                ..white
            },
        )
        .unwrap();
        let view = composition(&p);
        assert_eq!(view.keybed_rgb, [255; 3]);
        assert_eq!(view.outer_rgb, [expected; 3]);
    }
    p.set_composition(
        white.clone(),
        Color {
            rgb: [255, 254, 255],
            brightness: 95,
        },
    )
    .unwrap();
    assert_eq!(composition(&p).outer_rgb, [255, 254, 255]);
    assert_eq!(Preset::from_json(&p.to_json().unwrap()).unwrap(), p);
}

#[test]
fn composition_rejects_bad_keys_ranges_and_scope_without_losing_the_draft() {
    let mut p = Preset::empty("Offline", KeyboardLayout::Iso);
    let valid = Color {
        rgb: [1; 3],
        brightness: 100,
    };
    let invalid = Color {
        brightness: 101,
        ..valid
    };
    assert!(p.set_composition(valid.clone(), valid.clone()).is_err());
    p.kind = PresetKind::Lighting;
    p.lighting = Some(PresetLighting::Off {});
    assert!(p.set_composition(valid.clone(), valid.clone()).is_err());
    assert_eq!(p.lighting, Some(PresetLighting::Off {}));
    p.lighting = None;
    p.set_composition(valid.clone(), valid.clone()).unwrap();
    let saved = p.clone();
    assert!(p.set_composition(invalid.clone(), valid.clone()).is_err());
    assert!(p.set_composition(valid.clone(), invalid.clone()).is_err());
    assert_eq!(p, saved);
    p.layout = KeyboardLayout::Ansi;
    assert!(p.validate().is_err());
    for (name, color) in [
        ("EncoderClick", &valid),
        ("84", &valid),
        ("Backslash", &valid),
        ("Badge", &invalid),
        ("KeyA", &invalid),
    ] {
        let mut bad = saved.clone();
        if let Some(PresetLighting::StaticComposition { keys, .. }) = &mut bad.lighting {
            keys.insert(name.into(), color.clone().into());
        }
        assert!(bad.validate().is_err());
    }
    let raw = saved.to_json().unwrap();
    for patch in [
        r#""keys": {"KeyA":{"rgb":[1,2,3],"brightness":0},"KeyA":{"rgb":[4,5,6],"brightness":1}}"#,
        r#""keys": {}, "generated": true"#,
    ] {
        assert!(Preset::from_json(&raw.replace(r#""keys": {}"#, patch)).is_err());
    }
}

#[test]
fn captured_custom_lighting_survives_composition_without_changing_profile_replay() {
    use crate::model::{LightingChoice, LightingMode};
    let mut config = AppConfig::default();
    let device = config.ensure_device("fixture", KeyboardLayout::Iso);
    let lighting = &mut device.profile_mut().lighting;
    lighting.mode = LightingMode::PerKey;
    lighting.per_key.insert(
        "KeyA".into(),
        LightingChoice {
            color: [255, 0, 0],
            brightness: 100,
        },
    );
    let before = crate::backend::lighting_state_operations(device.profile()).unwrap();
    let mut p = Preset::from_settings("Captured", PresetKind::Lighting, device).unwrap();
    let default = Color {
        rgb: [0; 3],
        brightness: 0,
    };
    p.set_composition(default.clone(), default).unwrap();
    assert_eq!(composition(&p).keys["KeyA"].rgb, [255, 0, 0]);
    config.insert_preset("dual", p).unwrap();
    config.assign_preset("fixture", 0, "dual", 0).unwrap();
    let after =
        crate::backend::lighting_state_operations(config.devices["fixture"].profile()).unwrap();
    assert_eq!(before, after);
    let ops = preset_operations(&config.presets["dual"], 0, 0).unwrap();
    assert!(
        matches!(&ops[..], [HardwareOperation::SetZoneLighting{brightness_percent:0,..}, HardwareOperation::SetPerKeyLighting{keys}] if keys.len()==81)
    );
}

fn stage_a_preset() -> Preset {
    let mut p = Preset::empty("Static ISO", KeyboardLayout::Iso);
    p.kind = PresetKind::Lighting;
    p.lighting = Some(PresetLighting::PerKey {
        keys: BTreeMap::from([(
            "KeyA".into(),
            Color {
                rgb: [255, 0, 0],
                brightness: 100,
            }
            .into(),
        )]),
    });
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
    p
}

#[test]
fn composition_plans_raw_shared_base_and_exact_stage_a_key_table() {
    use crate::model::LightingTarget;
    let mut p = stage_a_preset();
    let json = p.to_json().unwrap();
    let ops = preset_operations(&Preset::from_json(&json).unwrap(), 0, 0).unwrap();
    let [HardwareOperation::SetZoneLighting {
        target: LightingTarget::Keybed,
        red: 0,
        green: 203,
        blue: 255,
        brightness_percent: 40,
    }, HardwareOperation::SetPerKeyLighting { keys }] = ops.as_slice()
    else {
        panic!("unexpected plan")
    };
    let mut slots = std::collections::BTreeSet::new();
    for key in keys {
        let id = key.physical_key_id;
        assert!(slots.insert(id));
        let color = [key.red, key.green, key.blue];
        assert_eq!(
            (color, key.brightness_percent),
            if id == 9 {
                ([255, 0, 0], 100)
            } else {
                ([255, 0, 255], 40)
            }
        );
    }
    assert_eq!(
        slots,
        (0..90)
            .filter(|i| ![6, 11, 29, 41, 59, 65, 71, 75, 84].contains(i))
            .collect()
    );
    // Recoloring keeps user A. Pure white base and its CORE value must reach
    // the encoder unmodified, even though the predicted grid color differs.
    p.set_composition(
        Color {
            rgb: [1, 3, 5],
            brightness: 50,
        },
        Color {
            rgb: [255; 3],
            brightness: 100,
        },
    )
    .unwrap();
    let edited = preset_operations(&p, 2, 1).unwrap();
    assert!(matches!(
        edited[0],
        HardwareOperation::SetZoneLighting {
            red: 255,
            green: 255,
            blue: 255,
            brightness_percent: 100,
            ..
        }
    ));
    let HardwareOperation::SetPerKeyLighting { keys } = &edited[1] else {
        panic!()
    };
    let view = composition(&p);
    for (name, id) in crate::keymap::keybed(KeyboardLayout::Iso) {
        let key = keys.iter().find(|k| k.physical_key_id == id).unwrap();
        assert_eq!(view.keys[name].custom, id == 9);
        assert_eq!(
            view.keys[name].rgb,
            glospace_protocol::PerKeyLighting::scale_rgb(
                [key.red, key.green, key.blue],
                key.brightness_percent
            )
            .unwrap()
        );
    }
    assert_eq!(view.keys["KeyS"].rgb, [1, 2, 3]);
    assert_eq!(view.keys["KeyA"].rgb, [255, 0, 0]);
}

#[test]
fn composition_stops_on_tuple_change_and_keeps_follow_up_plans_separate() {
    let p = stage_a_preset();
    let original = p.to_json().unwrap();
    let ops = preset_operations(&p, 0, 0).unwrap();
    for (observed, expected) in [
        (vec![(0, 1)], 0),
        (vec![(0, 0), (1, 0)], 1),
        (vec![(0, 0), (0, 0)], 2),
    ] {
        let mut reads = observed.into_iter();
        let mut sent = Vec::new();
        let r = plan::guarded_apply(
            &ops,
            (0, 0),
            || Ok(reads.next().unwrap()),
            |op| {
                sent.push(op.clone());
                Ok(())
            },
        );
        assert_eq!(sent, ops[..expected]);
        assert_eq!(r.is_ok(), expected == 2);
        assert!(reads.next().is_none());
    }
    for failed in 0..2 {
        let mut attempts = 0;
        let err = plan::guarded_apply(
            &ops,
            (0, 0),
            || Ok((0, 0)),
            |_| {
                attempts += 1;
                if attempts == failed + 1 {
                    Err("incomplete".into())
                } else {
                    Ok(())
                }
            },
        )
        .unwrap_err();
        assert_eq!(attempts, failed + 1);
        assert!(err.contains("partially updated"));
    }
    let mut follow = p.clone();
    let Some(PresetLighting::StaticComposition {
        keybed,
        outer,
        keys,
        ..
    }) = p.lighting.clone()
    else {
        panic!()
    };
    follow.lighting = Some(PresetLighting::LinkedBreathing {
        color: keybed,
        speed: 75,
    });
    assert!(matches!(
        preset_operations(&follow, 0, 0).unwrap().as_slice(),
        [HardwareOperation::SetLinkedBreathing(_)]
    ));
    follow.lighting = Some(PresetLighting::Off {});
    assert!(matches!(
        preset_operations(&follow, 0, 0).unwrap().as_slice(),
        [HardwareOperation::SetBuiltinLighting(_)]
    ));
    follow.lighting = Some(PresetLighting::PerKey { keys });
    assert!(
        matches!(preset_operations(&follow,0,0).unwrap().as_slice(),[HardwareOperation::SetPerKeyLighting{keys}] if keys.len()==1 && keys[0].physical_key_id==9)
    );
    follow.lighting = Some(PresetLighting::Solid { color: outer });
    assert!(matches!(
        preset_operations(&follow, 0, 0).unwrap().as_slice(),
        [HardwareOperation::SetLighting { .. }]
    ));
    assert_eq!(p.to_json().unwrap(), original);
}

#[test]
fn outer_breathing_matches_stage_b_and_stops_before_pulsing_on_interruption() {
    let mut p = stage_a_preset();
    let solid = p.to_json().unwrap();
    assert!(!solid.contains("outer_breathing_speed"));
    assert_eq!(Preset::from_json(&solid).unwrap(), p);
    let Some(PresetLighting::StaticComposition {
        keys,
        outer,
        outer_breathing_speed,
        ..
    }) = &mut p.lighting
    else {
        panic!()
    };
    for (name, brightness) in [("KeyS", 15), ("KeyD", 85)] {
        keys.insert(
            name.into(),
            Color {
                rgb: [255, 0, 255],
                brightness,
            }
            .into(),
        );
    }
    *outer = Color {
        rgb: [18, 52, 255],
        brightness: 45,
    };
    *outer_breathing_speed = Some(75);
    let json = p.to_json().unwrap();
    let view = composition(&p);
    assert_eq!(view.outer_rgb, [9, 26, 127]);
    assert!(view.badge.is_none());
    for (name, rgb) in [
        ("KeyA", [255, 0, 0]),
        ("KeyS", [38, 0, 38]),
        ("KeyF", [102, 0, 102]),
        ("KeyD", [217, 0, 217]),
    ] {
        assert_eq!(view.keys[name].rgb, rgb);
    }
    let ops = preset_operations(&Preset::from_json(&json).unwrap(), 0, 0).unwrap();
    let [HardwareOperation::SetPerKeyLighting { keys }, HardwareOperation::SetLinkedBreathing(effect)] =
        ops.as_slice()
    else {
        panic!()
    };
    assert_eq!(keys.len(), 81);
    assert!(!keys.iter().any(|k| k.physical_key_id == 84));
    let mut packet = [0u8; 64];
    packet[..9].copy_from_slice(&[7, 6, 5, 9, 9, 18, 52, 255, 0x96]);
    assert_eq!(effect.payload(), packet);
    for fail_table in [true, false] {
        let mut tuples = [(0, 0), (0, 1)].into_iter();
        let mut writes = 0;
        assert!(plan::guarded_apply(
            &ops,
            (0, 0),
            || Ok(tuples.next().unwrap()),
            |op| {
                writes += 1;
                assert_eq!(op, &ops[0]);
                if fail_table {
                    Err("short table".into())
                } else {
                    Ok(())
                }
            }
        )
        .is_err());
        assert_eq!(writes, 1);
    }
    let field = "\"outer_breathing_speed\": 75";
    for bad in [
        "\"outer_breathing_speed\": 101",
        "\"outer_breathing_speed\": 0, \"outer_breathing_speed\": 75",
        "\"outer_effect\": 8",
    ] {
        assert!(Preset::from_json(&json.replace(field, bad)).is_err());
    }
    for speed in [0, 1, 74, 100] {
        let input = json.replace(field, &format!("\"outer_breathing_speed\": {speed}"));
        let p = Preset::from_json(&input).unwrap();
        assert_eq!(
            composition(&p).breathing.unwrap().effective_speed(),
            (speed as u8).div_ceil(5) * 5
        );
    }
}

#[test]
fn badge_is_a_lighting_only_slot_on_the_wired_iso_preset_path() {
    let mut p = stage_a_preset();
    p.lighting = Some(PresetLighting::PerKey {
        keys: BTreeMap::from([(
            "Badge".into(),
            Color {
                rgb: [255, 0, 0],
                brightness: 100,
            }
            .into(),
        )]),
    });
    let ops = preset_operations(&p, 0, 0).unwrap();
    let [HardwareOperation::SetPerKeyLighting { keys }] = ops.as_slice() else {
        panic!()
    };
    assert_eq!(keys.len(), 1);
    assert_eq!(
        (
            keys[0].physical_key_id,
            keys[0].red,
            keys[0].brightness_percent
        ),
        (84, 255, 100)
    );
    // Preserve the host ID for old profile replay. Never turn it into an input.
    assert_eq!(
        crate::keymap::physical_key_id(KeyboardLayout::Iso, "Badge"),
        Some(158)
    );
    p.lighting = None;
    p.kind = PresetKind::Performance;
    p.performance = Some(PerformanceScope::PerKey {
        keys: BTreeMap::from([("Badge".into(), performance())]),
    });
    assert!(preset_operations(&p, 0, 0)
        .unwrap_err()
        .contains("actuation"));
}

#[test]
fn outer_palettes_use_the_observed_table_then_one_validated_base() {
    let mut p = stage_a_preset();
    assert!(!p.to_json().unwrap().contains("outer_palette"));
    for (effect, id, check) in [
        (OuterPalette::AcidMode, 5, 0xde),
        (OuterPalette::Rainbow, 13, 0xd6),
        (OuterPalette::HeartbeatSensor, 14, 0xd5),
        (OuterPalette::GloriousMode, 1, 0xe2),
    ] {
        for speed in 1u8..=100 {
            let Some(PresetLighting::StaticComposition {
                outer,
                outer_palette,
                keys,
                ..
            }) = &mut p.lighting
            else {
                panic!()
            };
            if speed == 75 {
                keys.insert("Badge".into(), keys["KeyA"].clone());
            } else {
                keys.remove("Badge");
            }
            outer.brightness = 45;
            *outer_palette = Some(OuterPaletteSettings { effect, speed });
            let view = composition(&p);
            assert_eq!(view.keys.len(), 81);
            assert_eq!(view.keys["KeyA"].rgb, [255, 0, 0]);
            assert_eq!(view.keys["KeyS"].rgb, [102, 0, 102]);
            assert_eq!(
                view.outer_palette(),
                Some((effect.linked(), speed.div_ceil(5) * 5))
            );
            assert!(view.breathing.is_none());
            let ops = preset_operations(&p, 0, 0);
            let step = speed.div_ceil(5) * 5;
            let ops = ops.unwrap();
            let [HardwareOperation::SetPerKeyLighting { keys }, HardwareOperation::SetBuiltinLighting(base)] =
                ops.as_slice()
            else {
                panic!("wrong application order")
            };
            assert_eq!(keys.len(), if speed == 75 { 82 } else { 81 });
            assert_eq!(base.effective_parameters(), Some((45, step)));
            assert_eq!(base.palette(), Some(effect.linked()));
            if speed == 75 {
                let mut expected = [0; 64];
                expected[..9].copy_from_slice(&[7, id, 5, 9, 8, 255, 0, 0, check]);
                assert_eq!(base.keybed_payload(), expected);
                for k in keys {
                    let red = matches!(k.physical_key_id, 9 | 84);
                    assert_eq!(
                        (k.red, k.green, k.blue, k.brightness_percent),
                        if red {
                            (255, 0, 0, 100)
                        } else {
                            (255, 0, 255, 40)
                        }
                    );
                }
                assert!(keys.iter().any(|k| k.physical_key_id == 84));
                assert_outer_stops_after_table(&ops);
                assert_eq!(Preset::from_json(&p.to_json().unwrap()).unwrap(), p);
            }
        }
    }
    let json = p.to_json().unwrap();
    for bad in [
        r#""speed": 0"#,
        r#""speed": 101"#,
        r#""speed": 75, "speed": 100"#,
        r#""speed": 100, "rgb": []"#,
    ] {
        assert!(Preset::from_json(&json.replace(r#""speed": 100"#, bad)).is_err());
    }
    assert!(Preset::from_json(&json.replace("glorious_mode", "surmount")).is_err());
    assert!(Preset::from_json(&json.replace(
        r#""outer_palette":"#,
        r#""outer_breathing_speed": 0, "outer_palette":"#
    ))
    .is_err());
    p.layout = KeyboardLayout::Ansi;
    assert!(preset_plan(&p, 0, 0).is_err());
}

#[test]
fn outer_effects_round_trip_and_keep_the_original_wave_field() {
    let mut p = stage_a_preset();
    assert!(!p.to_json().unwrap().contains("outer_wave"));
    for effect in OuterEffect::ALL {
        for speed in [0u8, 1, 74, 100, 101] {
            let Some(PresetLighting::StaticComposition { outer_effect, .. }) = &mut p.lighting
            else {
                panic!()
            };
            *outer_effect = Some(OuterEffectSettings { effect, speed });
            if speed > 100 {
                assert!(p.validate().is_err());
                continue;
            }
            let view = composition(&p);
            assert_eq!(view.outer_effect(), Some((effect, speed.div_ceil(5) * 5)));
            assert_eq!(view.keys["KeyA"].rgb, [255, 0, 0]);
            assert_eq!(view.outer_rgb, [0, 91, 114]);
            let json = p.to_json().unwrap();
            let restored = Preset::from_json(&json).unwrap();
            assert_eq!(restored, p);
            assert!(json.contains("outer_wave"));
            let ops = preset_operations(&restored, 0, 0);
            assert!(
                matches!(ops.unwrap().as_slice(),[HardwareOperation::SetPerKeyLighting{keys},_] if keys.len()==81 && keys.iter().all(|k| !k.breathing))
            );
            for conflict in [
                r#""outer_breathing_speed":0,"outer_wave":"#,
                r#""outer_palette":{"effect":"rainbow","speed":75},"outer_wave":"#,
            ] {
                assert!(Preset::from_json(&json.replace(r#""outer_wave":"#, conflict)).is_err());
            }
        }
    }
}

#[test]
fn outer_effects_match_sealed_reports_and_require_a_complete_table() {
    use OuterEffect::*;
    let mut p = stage_a_preset();
    for (effect, id, rgb, check) in [
        (Wave1, 2, [18, 52, 255], 0x9a),
        (Wave2, 3, [0, 255, 0], 0xdf),
        (SpiralingWave, 4, [18, 52, 255], 0x98),
        (Matrix3, 12, [255, 96, 0], 0x76),
        (DigitalTimes, 15, [0, 255, 0], 0xd3),
        (Pingpong, 17, [255, 0, 255], 0xd2),
        (Kamehemeha, 16, [255, 96, 0], 0x72),
        (Matrix2, 11, [0, 255, 0], 0xd7),
        (RippleGraff, 8, [18, 52, 255], 0x94),
        (FastRunWithoutTrace, 10, [18, 52, 255], 0x92),
    ] {
        let Some(PresetLighting::StaticComposition {
            outer_effect,
            outer,
            keys,
            ..
        }) = &mut p.lighting
        else {
            panic!()
        };
        *outer = Color {
            rgb,
            brightness: 45,
        };
        *outer_effect = Some(OuterEffectSettings { effect, speed: 75 });
        keys.insert("Badge".into(), keys["KeyA"].clone());
        let ops = preset_operations(&p, 0, 0).unwrap();
        let [HardwareOperation::SetPerKeyLighting { keys }, op] = ops.as_slice() else {
            panic!()
        };
        assert_eq!(keys.len(), 82);
        for k in keys {
            assert_eq!(
                (k.red, k.green, k.blue, k.brightness_percent),
                if matches!(k.physical_key_id, 9 | 84) {
                    (255, 0, 0, 100)
                } else {
                    (255, 0, 255, 40)
                }
            );
        }
        let payload = match op {
            HardwareOperation::SetPatternLighting(p) => p.keybed_payload(),
            HardwareOperation::SetWaveLighting(p) => p.keybed_payload(),
            HardwareOperation::SetReactiveLighting(p) => p.keybed_payload(),
            _ => panic!(),
        };
        let mut expected = [0; 64];
        expected[..9].copy_from_slice(&[7, id, 5, 9, 9, rgb[0], rgb[1], rgb[2], check]);
        assert_eq!(payload, expected);
        assert_outer_stops_after_table(&ops);
    }
}

fn assert_outer_stops_after_table(ops: &[HardwareOperation]) {
    for (partial, second) in [(true, (0, 0)), (false, (0, 1)), (false, (1, 0))] {
        let mut active = [(0, 0), second].into_iter();
        let mut sent = vec![];
        plan::guarded_apply(
            ops,
            (0, 0),
            || Ok(active.next().unwrap()),
            |op| {
                sent.push(op.clone());
                if partial {
                    Err("partial".to_owned())
                } else {
                    Ok(())
                }
            },
        )
        .unwrap_err();
        assert_eq!(sent, ops[..1]);
        assert_eq!(active.len(), usize::from(partial));
    }
}

#[test]
fn shared_override_envelope_is_independent_of_base_and_survives_apply() {
    let mut p = stage_a_preset();
    let legacy = p.to_json().unwrap();
    assert!(!legacy.contains("\"breathing\""));
    let explicit = legacy.replace("\"KeyA\": {", "\"KeyA\": {\"breathing\":false,");
    assert_eq!(
        Preset::from_json(&explicit).unwrap().to_json().unwrap(),
        legacy
    );
    for invalid in [
        "\"breathing\":2",
        "\"breathing\":null",
        "\"breathing\":true,\"breathing\":false",
        "\"speed\":75",
        "\"phase\":1",
        "\"mode\":3",
    ] {
        assert!(
            Preset::from_json(&legacy.replace("\"KeyA\": {", &format!("\"KeyA\": {{{invalid},")))
                .is_err(),
            "{invalid}"
        );
    }
    for (name, rgb, brightness) in [
        ("Badge", [255, 96, 0], 100),
        ("KeyS", [0, 0, 255], 100),
        ("KeyD", [0, 0, 255], 25),
        ("KeyF", [0, 255, 0], 100),
    ] {
        let Some(PresetLighting::StaticComposition { keys, .. }) = &mut p.lighting else {
            panic!()
        };
        keys.insert(
            name.into(),
            KeyOverride {
                rgb,
                brightness,
                breathing: true,
            },
        );
        let operations = preset_operations(&p, 0, 0).unwrap();
        let [HardwareOperation::SetZoneLighting { .. }, HardwareOperation::SetPerKeyLighting { keys }] =
            operations.as_slice()
        else {
            panic!()
        };
        assert!(keys.iter().any(|k| k.physical_key_id == 84 && k.breathing));
    }
    let mut digital = p.clone();
    let Some(PresetLighting::StaticComposition {
        outer_effect,
        outer,
        ..
    }) = &mut digital.lighting
    else {
        panic!()
    };
    *outer_effect = Some(OuterEffectSettings {
        effect: OuterEffect::DigitalTimes,
        speed: 75,
    });
    *outer = Color {
        rgb: [0, 255, 0],
        brightness: 45,
    };
    let ops = preset_operations(&digital, 0, 0).unwrap();
    let [HardwareOperation::SetPerKeyLighting { keys }, HardwareOperation::SetPatternLighting(effect)] =
        ops.as_slice()
    else {
        panic!()
    };
    let mut pulses: Vec<_> = keys
        .iter()
        .filter(|k| k.breathing)
        .map(|k| k.physical_key_id)
        .collect();
    pulses.sort_unstable();
    assert_eq!(pulses, [15, 21, 27, 84]);
    assert_eq!(keys.len(), 82);
    assert_eq!(
        &effect.keybed_payload()[..9],
        &[7, 15, 5, 9, 9, 0, 255, 0, 0xd3]
    );
    assert_outer_stops_after_table(&ops);
    let Some(PresetLighting::StaticComposition {
        outer_effect,
        outer_palette,
        ..
    }) = &mut digital.lighting
    else {
        panic!()
    };
    *outer_effect = None;
    *outer_palette = Some(OuterPaletteSettings {
        effect: OuterPalette::GloriousMode,
        speed: 50,
    });
    assert!(
        matches!(preset_operations(&digital, 0, 0).unwrap().as_slice(),
        [HardwareOperation::SetPerKeyLighting{..},HardwareOperation::SetBuiltinLighting(base)]
        if base.effective_parameters().unwrap().1==50)
    );
    for speed in [None, Some(0), Some(100)] {
        let Some(PresetLighting::StaticComposition {
            outer_breathing_speed,
            ..
        }) = &mut p.lighting
        else {
            panic!()
        };
        *outer_breathing_speed = speed;
        let view = composition(&p);
        assert!(view.has_breathing_overrides());
        let badge = view.badge.as_ref().unwrap();
        for (tick, gain) in [
            (0, 100),
            (19, 100),
            (20, 99),
            (1000, 50),
            (2000, 0),
            (3000, 50),
            (3999, 99),
            (4000, 100),
        ] {
            let at = |v: u32| (v * gain / 100) as u8;
            assert_eq!(view.keys["KeyA"].sample(tick), [255, 0, 0]);
            assert_eq!(view.keys["KeyQ"].sample(tick), [102, 0, 102]);
            assert_eq!(view.keys["KeyS"].sample(tick), [0, 0, at(255)]);
            assert_eq!(view.keys["KeyD"].sample(tick), [0, 0, at(64)]);
            assert_eq!(view.keys["KeyF"].sample(tick), [0, at(255), 0]);
            assert_eq!(badge.sample(tick), [at(255), at(96), 0]);
        }
        let restored = Preset::from_json(&p.to_json().unwrap()).unwrap();
        assert_eq!(p, restored);
        for profile in 0..3 {
            for layer in 0..3 {
                let ops = preset_operations(&restored, profile, layer).unwrap();
                assert_eq!(ops.len(), 2);
                let table = &ops[usize::from(speed.is_none())];
                let HardwareOperation::SetPerKeyLighting { keys } = table else {
                    panic!()
                };
                assert_eq!(keys.len(), 82);
                for k in keys {
                    assert_eq!(k.breathing, matches!(k.physical_key_id, 15 | 21 | 27 | 84));
                }
                assert!(table.description().contains("Breathing peak"));
                assert!(!table.description().contains("set-per-key-lighting"));
            }
        }
    }
}

#[test]
fn sparse_breathing_rejects_unknown_positions_and_cannot_turn_into_steady_writes() {
    let mut p = stage_a_preset();
    let entry = KeyOverride {
        rgb: [255, 3, 1],
        brightness: 50,
        breathing: true,
    };
    for (name, allowed) in [
        ("Badge", true),
        ("KeyD", true),
        ("158", false),
        ("Side", false),
        ("Backslash", false),
    ] {
        p.lighting = Some(PresetLighting::PerKey {
            keys: BTreeMap::from([(name.into(), entry.clone())]),
        });
        assert_eq!(p.validate().is_ok(), allowed);
        let ops = preset_operations(&p, 0, 0);
        assert_eq!(ops.is_ok(), allowed);
        if allowed {
            let PresetPlan::PerKeyBreathing(keys) = preset_plan(&p, 0, 0).unwrap() else {
                panic!()
            };
            assert_eq!(keys[name].sample(1000), [64, 1, 0]);
            let ops = ops.unwrap();
            let [HardwareOperation::SetPerKeyLighting { keys }] = ops.as_slice() else {
                panic!()
            };
            assert_eq!(keys.len(), 1);
            let k = keys[0];
            assert_eq!(
                (
                    k.physical_key_id,
                    k.red,
                    k.green,
                    k.blue,
                    k.brightness_percent,
                    k.breathing
                ),
                (if name == "Badge" { 84 } else { 21 }, 255, 3, 1, 50, true)
            );
            p.layout = KeyboardLayout::Ansi;
            assert!(p.validate().is_err());
            p.layout = KeyboardLayout::Iso;
        }
    }
    p.lighting = Some(PresetLighting::PerKey {
        keys: BTreeMap::from([(
            "KeyD".into(),
            KeyOverride {
                brightness: 101,
                ..entry
            },
        )]),
    });
    assert!(p.validate().is_err());
}

#[test]
fn selective_apply_rejects_maintenance_even_after_an_ordinary_operation() {
    use HardwareOperation::*;
    for maintenance in [
        Calibrate { stage: 4 },
        CalibrateFull,
        Reset,
        SetProfile {
            profile: 0,
            layer: 0,
        },
        Visualization {
            enabled: true,
            seconds: 1,
        },
    ] {
        maintenance.validate().unwrap();
        let operations = [SetInputLatency { latency_ms: 2 }, maintenance];
        assert!(plan::guarded_apply(
            &operations,
            (0, 0),
            || panic!("unexpected context query"),
            |_| panic!("unexpected submission"),
        )
        .is_err());
    }
}

#[test]
fn only_rate_alone_can_cross_layers_of_the_active_profile() {
    use HardwareOperation::*;
    let rate = SetPollingRate {
        profile: 1,
        rate_hz: 4000,
    };
    let active = (1, 0);
    let target = (1, 2);
    let mut sends = 0;
    plan::guarded_apply(
        std::slice::from_ref(&rate),
        target,
        || Ok(active),
        |_| {
            sends += 1;
            Ok(())
        },
    )
    .unwrap();
    let travel = PerformanceScope::All {
        settings: performance(),
    };
    let mut p = Preset::empty("Travel", KeyboardLayout::Iso);
    p.performance = Some(travel);
    let rt = preset_operations(&p, 1, 2).unwrap().remove(0);
    for other in [
        SetInputLatency { latency_ms: 16 },
        rt,
        SetLighting {
            red: 0,
            green: 0,
            blue: 200,
            brightness_percent: 40,
        },
    ] {
        assert!(!preset_target_matches(
            std::slice::from_ref(&other),
            target,
            active
        ));
        assert!(plan::guarded_apply(
            &[rate.clone(), other],
            target,
            || Ok(active),
            |_| {
                sends += 1;
                Ok(())
            }
        )
        .is_err());
    }
    for (selected, actual) in [(target, (2, 2)), ((0, 2), (0, 2)), (target, (1, 3))] {
        assert!(plan::guarded_apply(
            std::slice::from_ref(&rate),
            selected,
            || Ok(actual),
            |_| {
                sends += 1;
                Ok(())
            }
        )
        .is_err());
    }
    assert_eq!(sends, 1);
}
