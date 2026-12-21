// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::{
    model::{AppConfig, DeviceSettings, KeyboardLayout, LightingChoice, LightingTarget},
    HardwareOperation,
};
use serde_json::json;

fn lighting() -> Preset {
    let mut p = Preset::empty("My lights", KeyboardLayout::Iso);
    p.kind = PresetKind::Lighting;
    p.lighting = Some(PresetLighting::Zones {
        keybed: None,
        side: Some(Color {
            rgb: [255, 0, 64],
            brightness: 40,
        }),
    });
    p
}

#[test]
fn cross_kind_injection_fails_before_device_access_and_single_kind_plans_are_isolated() {
    for p in performance_templates().values() {
        let plan = preset_operations(p, 0, 0).unwrap();
        assert!(plan.iter().all(|o| !o.name().contains("lighting")));
        let mut contaminated = p.clone();
        contaminated.lighting = lighting().lighting;
        assert!(contaminated.validate().is_err());
        assert!(preset_operations(&contaminated, 0, 0).is_err());
    }
    let lights = lighting();
    assert!(preset_operations(&lights, 0, 0)
        .unwrap()
        .iter()
        .all(|o| o.name().contains("lighting")));
    for field in ["performance", "input_latency_ms", "polling_rate_hz"] {
        let mut raw = serde_json::to_value(&lights).unwrap();
        raw[field] = match field {
            "performance" => {
                serde_json::to_value(&performance_templates()["typing"].performance).unwrap()
            }
            "input_latency_ms" => json!(2),
            _ => json!(8000),
        };
        let p: Preset = serde_json::from_value(raw).unwrap();
        assert!(p.validate().is_err());
        assert!(preset_operations(&p, 0, 0).is_err());
    }
}

#[test]
fn templates_remain_available_after_user_edits_and_deletions() {
    let originals = performance_templates();
    assert_eq!(originals.len(), 5);
    assert!(originals.contains_key("mmo"));
    let mut config = AppConfig::default();
    config.presets.clear();
    assert_eq!(performance_templates(), originals);
    config
        .insert_preset("custom", originals["fps"].clone())
        .unwrap();
    config.rename_preset("custom", "Mine").unwrap();
    config.presets.get_mut("custom").unwrap().polling_rate_hz = Some(4000);
    config.restore_template("custom", "typing").unwrap();
    assert_eq!(config.presets["custom"].name, "Mine");
    assert_eq!(
        config.presets["custom"].performance,
        originals["typing"].performance
    );
    assert_eq!(config.presets["custom"].polling_rate_hz, None);
    assert_eq!(performance_templates(), originals);
    assert!(AppConfig::default()
        .presets
        .values()
        .all(|p| p.kind == PresetKind::Performance));
}

fn legacy_mixed() -> serde_json::Value {
    let mut raw = serde_json::to_value(&performance_templates()["typing"]).unwrap();
    raw.as_object_mut().unwrap().remove("kind");
    raw["name"] = json!("User-modified starter");
    raw["lighting"] = json!({"scope":"solid", "color":{"rgb":[12,34,56],"brightness":37}});
    raw
}

#[test]
fn version_three_mixed_presets_split_with_collision_safe_ids_and_both_assignments() {
    let mut config = AppConfig::default();
    config.ensure_device("fixture", KeyboardLayout::Iso);
    let original_devices = config.devices.clone();
    let mut raw = serde_json::to_value(&config).unwrap();
    raw["version"] = json!(3);
    raw.as_object_mut()
        .unwrap()
        .remove("lighting_preset_assignments");
    let mut empty_legacy =
        serde_json::to_value(Preset::empty("Retained", KeyboardLayout::Iso)).unwrap();
    empty_legacy.as_object_mut().unwrap().remove("kind");
    raw["presets"] = json!({"fps":legacy_mixed(),"fps-lighting":empty_legacy});
    raw["preset_assignments"] = json!({"fixture":{"0":{"preset_id":"fps","layer":2}}});
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("profiles.json");
    let text = serde_json::to_string(&raw).unwrap();
    std::fs::write(&path, &text).unwrap();
    let migrated = AppConfig::load(&path).unwrap();
    assert_eq!(migrated.devices, original_devices);
    assert_eq!(migrated.presets.len(), 3);
    assert_eq!(migrated.presets["fps"].name, "User-modified starter");
    assert_eq!(migrated.presets["fps"].kind, PresetKind::Performance);
    assert_eq!(
        migrated.presets["fps-lighting-2"].kind,
        PresetKind::Lighting
    );
    assert_eq!(migrated.assigned_preset("fixture", 0, 2).unwrap().0, "fps");
    assert_eq!(
        migrated
            .assigned_preset_kind(PresetKind::Lighting, "fixture", 0, 2)
            .unwrap()
            .0,
        "fps-lighting-2"
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
    migrated.save_if_unchanged(&path, &migrated).unwrap();
    assert_eq!(AppConfig::load(&path).unwrap(), migrated);
}

#[test]
fn legacy_lighting_only_and_mixed_imports_preserve_every_group() {
    let mut raw = legacy_mixed();
    let document = |preset| {
        json!({"version":1,"format":"glospace-preset","model":"gmmk3-pro-he-75-wired","preset":preset}).to_string()
    };
    let mixed = parse_import(&document(raw.clone())).unwrap();
    assert_eq!(mixed.len(), 2);
    let mut config = AppConfig::default();
    let ids = config.import_presets("imported", mixed).unwrap();
    assert_eq!(ids, ["imported", "imported-lighting"]);
    let before = config.clone();
    assert!(config
        .import_presets("imported", parse_import(&document(raw.clone())).unwrap())
        .is_err());
    assert_eq!(config, before);
    raw["performance"] = json!(null);
    raw["input_latency_ms"] = json!(null);
    let lights = parse_import(&document(raw)).unwrap();
    assert_eq!(lights.len(), 1);
    assert_eq!(lights[0].kind, PresetKind::Lighting);
    assert_eq!(
        Preset::from_json(&lights[0].to_json().unwrap()).unwrap(),
        lights[0]
    );
}

#[test]
fn independent_assignments_do_not_replace_each_other_or_modify_device_drafts() {
    let mut c = AppConfig::default();
    c.ensure_device("fixture", KeyboardLayout::Iso);
    c.insert_preset("lights", lighting()).unwrap();
    let devices = c.devices.clone();
    c.assign_preset("fixture", 0, "fps", 0).unwrap();
    c.assign_preset("fixture", 0, "lights", 0).unwrap();
    assert_eq!(c.assigned_preset("fixture", 0, 0).unwrap().0, "fps");
    assert_eq!(
        c.assigned_preset_kind(PresetKind::Lighting, "fixture", 0, 0)
            .unwrap()
            .0,
        "lights"
    );
    assert!(c.delete_preset("lights").is_err());
    c.unassign_preset_kind(PresetKind::Lighting, "fixture", 0)
        .unwrap();
    c.delete_preset("lights").unwrap();
    assert!(c.assigned_preset("fixture", 0, 0).is_some());
    assert_eq!(c.devices, devices);
    let mut contaminated = performance_templates()["typing"].clone();
    contaminated.kind = PresetKind::Lighting;
    assert!(c.update_preset("fps", contaminated).is_err());
}

#[test]
fn independent_zone_plans_and_captured_drafts_do_not_touch_the_other_category() {
    let side = preset_operations(&lighting(), 0, 0).unwrap();
    assert_eq!(side.len(), 1);
    assert!(matches!(
        side[0],
        HardwareOperation::SetZoneLighting {
            target: LightingTarget::Side,
            ..
        }
    ));
    let mut device = DeviceSettings::default();
    device.profile_mut().lighting.target = LightingTarget::Side;
    device.profile_mut().lighting.side_palette = Some(LightingChoice {
        color: [1, 2, 3],
        brightness: 35,
    });
    let p = Preset::from_settings("Captured", PresetKind::Lighting, &device).unwrap();
    assert_eq!(
        preset_operations(&p, 0, 0).unwrap(),
        crate::backend::lighting_state_operations(device.profile()).unwrap()
    );
    assert!(p.performance.is_none() && p.input_latency_ms.is_none() && p.polling_rate_hz.is_none());
    device.profile_mut().lighting.target = LightingTarget::Keybed;
    assert!(matches!(
        preset_operations(
            &Preset::from_settings("Captured", PresetKind::Lighting, &device).unwrap(),
            0,
            0
        )
        .unwrap()[0],
        HardwareOperation::SetZoneLighting {
            target: LightingTarget::Keybed,
            ..
        }
    ));
    device.profile_mut().lighting.target = LightingTarget::Both;
    let operations = crate::backend::lighting_state_operations(device.profile()).unwrap();
    assert_eq!(operations.len(), 2);
    assert!(operations
        .iter()
        .all(|op| matches!(op, HardwareOperation::SetZoneLighting { .. })));
    let performance = Preset::from_settings("Captured", PresetKind::Performance, &device).unwrap();
    assert!(performance.lighting.is_none());
}

#[test]
fn serialized_lighting_has_no_performance_fields_and_ambiguous_legacy_data_is_rejected() {
    let json = lighting().to_json().unwrap();
    for unrelated in ["performance", "polling_rate_hz", "input_latency_ms"] {
        assert!(!json.contains(unrelated));
    }
    let ambiguous =
        r#"{"version":3,"version":2,"devices":{},"presets":{},"preset_assignments":{}}"#;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("profiles.json");
    std::fs::write(&path, ambiguous).unwrap();
    assert!(AppConfig::load(&path)
        .unwrap_err()
        .contains("Duplicate JSON key"));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), ambiguous);
    let mut raw = legacy_mixed();
    raw["performance"] = json!(null);
    raw["input_latency_ms"] = json!(null);
    let portable = json!({"version":1,"format":"glospace-preset","model":"gmmk3-pro-he-75-wired","preset":raw}).to_string();
    let duplicate = portable.replace("\"brightness\":37", "\"brightness\":40,\"brightness\":37");
    assert_ne!(portable, duplicate);
    assert!(parse_import(&duplicate)
        .unwrap_err()
        .contains("Duplicate JSON key"));
}

#[test]
fn linked_apply_checks_active_target_then_sends_only_the_observed_effect() {
    let mut preset = lighting();
    preset.lighting = Some(PresetLighting::LinkedBreathing {
        color: Color {
            rgb: [0x12, 0x34, 0xff],
            brightness: 41,
        },
        speed: 74,
    });
    let planned = preset_operations(&preset, 0, 0).unwrap();
    let [HardwareOperation::SetLinkedBreathing(effect)] = planned.as_slice() else {
        panic!("expected exactly one linked effect operation");
    };
    assert_eq!(
        &effect.payload()[..9],
        &[7, 6, 5, 9, 9, 0x12, 0x34, 0xff, 0x96]
    );
    let mut reply = [0; 65];
    reply[1] = 0x85;
    for response in [&reply[..4], &reply[..]] {
        let mut writes = Vec::new();
        let result = super::plan::guarded_apply(
            &planned,
            (0, 0),
            || super::plan::active_tuple_for_apply(response),
            |op| {
                writes.push(op.clone());
                Ok(())
            },
        );
        if response.len() == 65 {
            result.unwrap();
            assert_eq!(writes, planned);
        } else {
            assert!(result.unwrap_err().contains("Incomplete"));
            assert!(writes.is_empty());
        }
    }
}

#[test]
fn breathing_requires_iso_lighting_and_stays_out_of_profile_replay() {
    let mut preset = lighting();
    preset.lighting = Some(PresetLighting::LinkedBreathing {
        color: Color {
            rgb: [200, 30, 18],
            brightness: 41,
        },
        speed: 74,
    });
    let wire_file = preset.to_json().unwrap();
    assert_eq!(Preset::from_json(&wire_file).unwrap(), preset);
    for pair in [(0, 0), (1, 2), (2, 1)] {
        assert!(matches!(
            preset_plan(&preset, pair.0, pair.1),
            Ok(PresetPlan::LinkedBreathing(_))
        ));
        assert!(matches!(
            preset_operations(&preset, pair.0, pair.1)
                .unwrap()
                .as_slice(),
            [HardwareOperation::SetLinkedBreathing(_)]
        ));
    }
    assert!(preset_plan(&preset, 3, 0).is_err());
    let original: serde_json::Value = serde_json::from_str(&wire_file).unwrap();
    for (pointer, value) in [
        ("/preset/layout", json!("ansi")),
        ("/preset/kind", json!("performance")),
        ("/preset/lighting/speed", json!(101)),
        ("/preset/lighting/color/brightness", json!(101)),
        ("/preset/lighting/scope", json!("side_breathing")),
        ("/model", json!("gmmk3-he-ansi")),
    ] {
        let mut bad = original.clone();
        *bad.pointer_mut(pointer).unwrap() = value;
        assert!(Preset::from_json(&bad.to_string()).is_err(), "{pointer}");
    }
    let mut bad = original;
    bad["preset"]["lighting"]["side"] = json!({"rgb":[1,2,3], "brightness":3});
    assert!(Preset::from_json(&bad.to_string()).is_err());
    let mut config = AppConfig::default();
    let device = config.ensure_device("fixture", KeyboardLayout::Iso).clone();
    let before = crate::full_profile_operations(&device).unwrap();
    config.insert_preset("pulsing", preset.clone()).unwrap();
    config.assign_preset("fixture", 0, "pulsing", 0).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("profiles.json");
    config.save(&path).unwrap();
    let canonical = std::fs::read_to_string(&path).unwrap();
    let legacy = canonical.replace("linked_breathing", "keybed_breathing");
    assert_ne!(canonical, legacy);
    std::fs::write(&path, &legacy).unwrap();
    assert_eq!(AppConfig::load(&path).unwrap(), config);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), legacy);
    assert_eq!(
        crate::full_profile_operations(config.device("fixture").unwrap()).unwrap(),
        before
    );
}

#[test]
fn stored_core_levels_survive_config_load_capture_and_portable_import() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("profiles.json");
    let mut config = AppConfig::default();
    let device = config.ensure_device("fixture", KeyboardLayout::Iso);
    let settings = &mut device.profile_mut().lighting;
    settings.palette.brightness = 100;
    settings.side_palette = Some(LightingChoice {
        brightness: 96,
        ..settings.palette
    });
    settings.per_key.insert(
        "KeyA".into(),
        LightingChoice {
            brightness: 41,
            ..settings.palette
        },
    );
    let original = crate::backend::lighting_state_operations(device.profile()).unwrap();
    assert!(matches!(
        original.as_slice(),
        [
            HardwareOperation::SetZoneLighting {
                target: LightingTarget::Keybed,
                brightness_percent: 100,
                ..
            },
            HardwareOperation::SetZoneLighting {
                target: LightingTarget::Side,
                brightness_percent: 96,
                ..
            }
        ]
    ));
    config.save(&path).unwrap();
    let restored = AppConfig::load(&path).unwrap();
    let device = restored.device("fixture").unwrap();
    assert_eq!(device.profile().lighting.per_key["KeyA"].brightness, 41);
    assert_eq!(
        crate::backend::lighting_state_operations(device.profile()).unwrap(),
        original
    );
    let preset = Preset::from_settings("Restored", PresetKind::Lighting, device).unwrap();
    let imported = Preset::from_json(&preset.to_json().unwrap()).unwrap();
    assert_eq!(preset_operations(&imported, 0, 0).unwrap(), original);
}
