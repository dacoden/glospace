// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::model::{
    DeviceSettings, KeyPerformanceSettings, KeyTargetMode, KeyboardLayout, LightingChoice,
    LightingMode, ProfileSettings, RapidTriggerSettings,
};

#[test]
fn invalid_single_operation_is_rejected_before_opening_hardware() {
    let error = execute_operation(
        Some("/not-a-device"),
        &HardwareOperation::SetLighting {
            red: 0,
            green: 203,
            blue: 255,
            brightness_percent: 101,
        },
        |_, _| {},
    )
    .unwrap_err();
    assert!(error.contains("brightness"), "{error}");
}

#[test]
fn blocked_polling_batch_cannot_send_earlier_operations() {
    for rate_hz in [125, 250, 500, 1000] {
        let blocked = HardwareOperation::SetPollingRate {
            profile: 0,
            rate_hz,
        };
        let batch = [
            HardwareOperation::SetProfile {
                profile: 0,
                layer: 0,
            },
            blocked.clone(),
        ];
        for error in [
            execute_sequence(Some("/not-a-device"), &batch, |_, _| {}).unwrap_err(),
            execute_operation(Some("/not-a-device"), &blocked, |_, _| {}).unwrap_err(),
        ] {
            assert!(
                error.contains(&format!("Polling rate {rate_hz}Hz is not safe")),
                "{error}"
            );
        }
    }
}

#[test]
fn invalid_batch_is_rejected_before_opening_any_hardware() {
    let operations = [
        HardwareOperation::SetProfile {
            profile: 0,
            layer: 0,
        },
        HardwareOperation::SetInputLatency { latency_ms: 3 },
    ];
    let error = execute_sequence(Some("/not-a-device"), &operations, |_, _| {}).unwrap_err();
    assert!(error.contains("Invalid input latency"), "{error}");
}

#[test]
fn invalid_public_settings_return_errors_instead_of_panicking() {
    let mut settings = DeviceSettings {
        selected_profile: 256,
        ..Default::default()
    };
    assert!(full_profile_operations(&settings).is_err());
    settings.selected_profile = 0;
    settings.profiles.clear();
    assert!(full_profile_operations(&settings).is_err());
}

#[test]
fn automatic_lighting_never_changes_selection_performance_or_calibration() {
    let operations = lighting_state_operations(&ProfileSettings::default()).unwrap();
    assert_eq!(operations.len(), 1);
    assert!(matches!(
        operations[0],
        HardwareOperation::SetLighting { .. }
    ));
}

#[test]
fn full_apply_orders_profile_performance_actuation_and_lighting() {
    let device = DeviceSettings::default();
    let operations = full_profile_operations(&device).unwrap();
    let names = operations
        .iter()
        .map(HardwareOperation::name)
        .collect::<Vec<_>>();
    assert_eq!(
        names,
        [
            "set-profile",
            "set-polling-rate",
            "set-input-latency",
            "set-actuation",
            "set-lighting"
        ]
    );
}

#[test]
fn per_key_rt_uses_layout_mapping_and_every_supported_parameter() {
    let mut device = DeviceSettings::default();
    let layer = device.layer_mut();
    layer.target_mode = KeyTargetMode::PerKey;
    layer.per_key.insert(
        "Enter".to_owned(),
        KeyPerformanceSettings {
            actuation_mm: 1.2,
            deadzone_mm: 3.1,
            rapid_trigger: RapidTriggerSettings {
                enabled: true,
                press_sensitivity_mm: 0.2,
                release_sensitivity_mm: 0.4,
            },
        },
    );

    let operations = full_profile_operations(&device).unwrap();
    assert!(operations.iter().any(|operation| matches!(
        operation,
        HardwareOperation::SetRapidTrigger {
            physical_key_id: Some(80),
            actuation_mm,
            press_sensitivity_mm,
            release_sensitivity_mm,
            deadzone_mm,
            ..
        } if *actuation_mm == 1.2
            && *press_sensitivity_mm == 0.2
            && *release_sensitivity_mm == 0.4
            && *deadzone_mm == 3.1
    )));
}

#[test]
fn per_key_lighting_maps_logical_keys_for_layout() {
    let mut profile = ProfileSettings::default();
    profile.lighting.mode = LightingMode::PerKey;
    profile.lighting.per_key.insert(
        "Enter".to_owned(),
        LightingChoice {
            color: [1, 2, 3],
            brightness: 50,
        },
    );

    let operations = lighting_operations(&profile).unwrap();
    assert!(matches!(
        &operations[0],
        HardwareOperation::SetPerKeyLighting { keys }
            if keys[0].physical_key_id == 80
    ));

    profile.layout = KeyboardLayout::Ansi;
    let operations = lighting_operations(&profile).unwrap();
    assert!(matches!(
        &operations[0],
        HardwareOperation::SetPerKeyLighting { keys }
            if keys[0].physical_key_id == 81
    ));
}

#[test]
fn legacy_full_profile_never_restores_excluded_categories() {
    for travel in [true, false] {
        let mut d = DeviceSettings::default();
        d.layer_mut().omit_travel = travel;
        d.layer_mut().omit_latency = !travel;
        assert!(full_profile_operations(&d).unwrap_err().contains("omitted"));
    }
}

#[test]
fn legacy_paths_cannot_bypass_context_or_layout_preflight() {
    use crate::model::AppConfig;
    let mut config = AppConfig::default();
    let device = DeviceDescriptor {
        id: "board".into(),
        path: "fixture".into(),
        name: "test".into(),
        layout: "ISO".into(),
        device_type: "keyboard".into(),
        vendor_id: glospace_protocol::VENDOR_ID,
        product_id: glospace_protocol::PRODUCT_ID,
    };
    let saved = config.ensure_device("board", KeyboardLayout::Ansi);
    let ops = full_profile_operations(saved).unwrap();
    assert!(execute_full_profile(&config, &device, &ops)
        .unwrap_err()
        .contains("replay is disabled"));
    assert!(execute_selected(&device, &ops)
        .unwrap_err()
        .contains("guarded"));
    for i in [1, 3] {
        assert!(execute_operation(None, &ops[i], |_, _| {})
            .unwrap_err()
            .contains("guarded"));
        assert!(execute_selected(&device, &ops[i..=i])
            .unwrap_err()
            .contains("guarded"));
    }
    let saved = config.device_mut("board").unwrap();
    saved.profile_mut().layout = KeyboardLayout::Iso;
    saved.profile_mut().polling_rate_hz = 4000;
    assert!(execute_full_profile(&config, &device, &ops)
        .unwrap_err()
        .contains("replay is disabled"));
}

#[test]
fn legacy_replay_cannot_silently_drop_unknown_keys() {
    for name in ["Unknown", "Badge"] {
        let mut d = DeviceSettings::default();
        let layer = d.layer_mut();
        layer.target_mode = KeyTargetMode::PerKey;
        for key in ["KeyA", name] {
            layer.per_key.insert(key.into(), Default::default());
        }
        assert!(full_profile_operations(&d).unwrap_err().contains(name));
        let lighting = &mut d.profile_mut().lighting;
        lighting.mode = LightingMode::PerKey;
        for key in ["KeyA", name] {
            lighting.per_key.insert(key.into(), Default::default());
        }
        assert!(lighting_state_operations(d.profile())
            .unwrap_err()
            .contains(name));
    }
}
