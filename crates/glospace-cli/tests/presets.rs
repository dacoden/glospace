// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
//! Every command uses a temporary config and invalid HID path; no device I/O.
use glospace_core::{
    model::{AppConfig, KeyboardLayout},
    presets::{preset_operations, Preset},
};
use std::{
    path::Path,
    process::{Command, Output},
};

fn run(config: &Path, arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_glospace-cli"))
        .args([
            "--trace-hid",
            "--device-path",
            "/not-a-device",
            "preset",
            "--config",
        ])
        .arg(config)
        .args(arguments)
        .output()
        .unwrap()
}
fn success(config: &Path, arguments: &[&str]) -> String {
    let result = run(config, arguments);
    assert!(
        result.status.success(),
        "{arguments:?}: {}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(result.stderr.is_empty());
    String::from_utf8(result.stdout).unwrap()
}

#[test]
fn full_software_library_lifecycle_and_mapping_changes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("profiles.json");
    let file = dir.path().join("export.json");
    let file = file.to_str().unwrap();
    let mut initial = AppConfig::default();
    initial.ensure_device("fixture", KeyboardLayout::Iso);
    initial.save(&path).unwrap();
    assert!(success(&path, &["list"]).contains("FPS"));
    success(&path, &["duplicate", "fps", "custom", "Custom"]);
    success(&path, &["rename", "custom", "Renamed"]);
    success(&path, &["export", "custom", file]);
    success(&path, &["import", "imported", file]);
    success(
        &path,
        &[
            "assign",
            "imported",
            "--device-id",
            "fixture",
            "--profile",
            "2",
            "--layer",
            "3",
        ],
    );
    assert!(success(&path, &["mappings"]).contains("imported"));
    assert!(!run(&path, &["delete", "imported"]).status.success());
    success(
        &path,
        &[
            "assign",
            "typing",
            "--device-id",
            "fixture",
            "--profile",
            "2",
        ],
    );
    assert_eq!(
        AppConfig::load(&path)
            .unwrap()
            .assigned_preset("fixture", 1, 0)
            .unwrap()
            .0,
        "typing"
    );
    success(
        &path,
        &["unassign", "--device-id", "fixture", "--profile", "2"],
    );
    success(&path, &["delete", "imported"]);
    success(&path, &["create", "empty", "Empty"]);
    success(&path, &["update", "empty", file]);
    assert_eq!(
        AppConfig::load(&path).unwrap().presets["empty"].name,
        "Renamed"
    );
    let json = success(&path, &["show", "custom"]);
    assert_eq!(Preset::from_json(&json).unwrap().name, "Renamed");
    assert_eq!(AppConfig::load(&path).unwrap().devices, initial.devices);
}

#[test]
fn cli_preset_preview_matches_gui_shared_plan_for_every_profile_layer() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("profiles.json");
    let config = AppConfig::default();
    config.save(&path).unwrap();
    let original = std::fs::read(&path).unwrap();
    for profile in 1..=3 {
        for layer in 1..=3 {
            let output = success(
                &path,
                &[
                    "apply",
                    "fps",
                    "--device-id",
                    "disconnected",
                    "--profile",
                    &profile.to_string(),
                    "--layer",
                    &layer.to_string(),
                ],
            );
            let expected =
                preset_operations(&config.presets["fps"], profile - 1, layer - 1).unwrap();
            for command in expected {
                assert!(output.lines().any(|line| line == command.description()));
            }
            assert!(output.contains("Preview only: no HID access"));
            assert!(!output
                .lines()
                .any(|line| line.starts_with("set-profile") || line.starts_with("calibrate")));
        }
    }
    assert_eq!(std::fs::read(&path).unwrap(), original);
}

#[test]
fn invalid_import_update_and_blocked_apply_leave_config_untouched() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("profiles.json");
    let file = dir.path().join("bad.json");
    let config = AppConfig::default();
    config.save(&path).unwrap();
    let original = std::fs::read(&path).unwrap();
    let bad = config.presets["fps"].to_json().unwrap().replace(
        "\"kind\": \"performance\"",
        "\"kind\": \"performance\", \"polling_rate_hz\": 1000",
    );
    std::fs::write(&file, bad).unwrap();
    for command in ["import", "update"] {
        let result = run(&path, &[command, "fps", file.to_str().unwrap()]);
        assert!(!result.status.success());
        assert!(!String::from_utf8_lossy(&result.stderr).contains("TX ["));
        assert_eq!(std::fs::read(&path).unwrap(), original);
    }
    let bad_config = String::from_utf8(original).unwrap().replace(
        "\"kind\": \"performance\"",
        "\"kind\": \"performance\", \"polling_rate_hz\": 1000",
    );
    std::fs::write(&path, &bad_config).unwrap();
    let result = run(
        &path,
        &[
            "apply",
            "fps",
            "--device-id",
            "fixture",
            "--profile",
            "1",
            "--confirm",
        ],
    );
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("not safe"));
    assert!(!String::from_utf8_lossy(&result.stderr).contains("TX ["));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), bad_config);
}

#[test]
fn typed_libraries_templates_and_zone_previews_use_no_hardware() {
    use glospace_core::presets::{Color, PresetKind, PresetLighting};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("profiles.json");
    let mut config = AppConfig::default();
    config.ensure_device("fixture", KeyboardLayout::Iso);
    config.save(&path).unwrap();
    assert!(success(&path, &["templates"]).contains("MMO"));
    success(&path, &["from-template", "mmo", "custom-mmo", "My MMO"]);
    success(&path, &["restore-template", "custom-mmo", "typing"]);
    assert_eq!(
        AppConfig::load(&path).unwrap().presets["custom-mmo"].name,
        "My MMO"
    );
    success(
        &path,
        &["create", "lights", "My lighting", "--kind", "lighting"],
    );
    let mut light = Preset::empty("My lighting", KeyboardLayout::Iso);
    light.kind = PresetKind::Lighting;
    light.lighting = Some(PresetLighting::Zones {
        keybed: None,
        side: Some(Color {
            rgb: [1, 2, 3],
            brightness: 35,
        }),
    });
    let file = dir.path().join("lights.json");
    light.export(&file).unwrap();
    success(&path, &["update", "lights", file.to_str().unwrap()]);
    assert!(!run(&path, &["update", "fps", file.to_str().unwrap()])
        .status
        .success());
    success(
        &path,
        &["assign", "fps", "--device-id", "fixture", "--profile", "1"],
    );
    success(
        &path,
        &[
            "assign",
            "lights",
            "--device-id",
            "fixture",
            "--profile",
            "1",
        ],
    );
    let c = AppConfig::load(&path).unwrap();
    assert_eq!(c.assigned_preset("fixture", 0, 0).unwrap().0, "fps");
    assert_eq!(
        c.assigned_preset_kind(PresetKind::Lighting, "fixture", 0, 0)
            .unwrap()
            .0,
        "lights"
    );
    let before = std::fs::read(&path).unwrap();
    let plan = success(
        &path,
        &[
            "apply",
            "lights",
            "--device-id",
            "fixture",
            "--profile",
            "1",
        ],
    );
    assert!(plan.contains("set-zone-lighting --target side"));
    assert!(!plan.lines().any(|line| line.starts_with("set-actuation")
        || line.starts_with("set-input-latency")
        || line.starts_with("set-polling")));
    assert_eq!(std::fs::read(&path).unwrap(), before);
    success(
        &path,
        &[
            "unassign",
            "--kind",
            "lighting",
            "--device-id",
            "fixture",
            "--profile",
            "1",
        ],
    );
    assert!(AppConfig::load(&path)
        .unwrap()
        .assigned_preset("fixture", 0, 0)
        .is_some());
    for target in ["keybed", "side"] {
        let output = Command::new(env!("CARGO_BIN_EXE_glospace-cli"))
            .args([
                "--trace-hid",
                "--device-path",
                "/not-a-device",
                "set-zone-lighting",
                "--target",
                target,
                "--color",
                "123456",
                "--brightness",
                "40",
            ])
            .output()
            .unwrap();
        assert!(output.status.success());
        assert!(output.stderr.is_empty());
        assert!(String::from_utf8(output.stdout)
            .unwrap()
            .contains("Preview only; no HID access"));
    }
}

#[test]
fn breathing_round_trip_and_unconfirmed_apply_preview_the_linked_operation_offline() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("profiles.json");
    let export = dir.path().join("breathing.json");
    let mut config = AppConfig::default();
    config.ensure_device("fixture", KeyboardLayout::Iso);
    config.save(&path).unwrap();
    let configure = |id| {
        vec![
            "set-breathing",
            id,
            "--color",
            "1234ff",
            "--brightness",
            "41",
            "--core-brightness",
            "--speed",
            "74",
        ]
    };
    success(&path, &["create", "pulse", "Evening", "--kind", "lighting"]);
    success(&path, &configure("pulse"));
    success(&path, &["export", "pulse", export.to_str().unwrap()]);
    let canonical = std::fs::read_to_string(&export).unwrap();
    assert!(canonical.contains("\"linked_breathing\""));
    // Import a portable file from the earlier preview-only release.
    std::fs::write(
        &export,
        canonical.replace("linked_breathing", "keybed_breathing"),
    )
    .unwrap();
    success(&path, &["import", "restored", export.to_str().unwrap()]);
    let saved = AppConfig::load(&path).unwrap();
    assert_eq!(saved.presets["restored"], saved.presets["pulse"]);
    assert_eq!(saved.devices, config.devices);
    let original = std::fs::read(&path).unwrap();
    let apply = ["apply", "pulse", "--device-id", "fixture", "--profile", "2"];
    for output in [
        success(&path, &["preview", "restored"]),
        success(&path, &apply),
    ] {
        for expected in [
            "Linked Breathing #1234FF",
            "brightness 45%",
            "speed 75%",
            "inverse step 5/20",
            "both side strips and badge",
            "per-key override tables untouched",
        ] {
            assert!(output.contains(expected), "{output}");
        }
    }
    assert!(success(&path, &apply).contains("Preview only: no HID access"));
    assert!(!run(&path, &configure("fps")).status.success());
    assert_eq!(std::fs::read(&path).unwrap(), original);
}

#[test]
fn reactive_round_trip_offers_only_qualified_manual_operations() {
    for (command, label, scope) in [
        ("set-ripple-graff", "Ripple Graff", "ripple_graff"),
        (
            "set-pass-without-trace",
            "Pass Without Trace",
            "pass_without_trace",
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("profiles.json");
        let file = dir.path().join("effect.json");
        let mut config = AppConfig::default();
        let original = config.ensure_device("fixture", KeyboardLayout::Iso).clone();
        config.save(&path).unwrap();
        success(
            &path,
            &["create", "effect", "Test effect", "--kind", "lighting"],
        );
        success(
            &path,
            &[
                command,
                "effect",
                "--color",
                "1234FF",
                "--brightness",
                "41",
                "--core-brightness",
                "--speed",
                "74",
            ],
        );
        success(&path, &["export", "effect", file.to_str().unwrap()]);
        let portable = std::fs::read_to_string(&file).unwrap();
        assert!(portable.contains(scope));
        success(&path, &["import", "imported", file.to_str().unwrap()]);
        success(
            &path,
            &[
                "assign",
                "imported",
                "--device-id",
                "fixture",
                "--profile",
                "1",
            ],
        );
        let saved = AppConfig::load(&path).unwrap();
        assert_eq!(saved.presets["effect"], saved.presets["imported"]);
        assert_eq!(saved.device("fixture").unwrap(), &original);
        assert!(matches!(
            preset_operations(&saved.presets["imported"], 0, 0)
                .unwrap()
                .as_slice(),
            [glospace_core::HardwareOperation::SetReactiveLighting(_)]
        ));
        assert_eq!(
            glospace_core::full_profile_operations(saved.device("fixture").unwrap()).unwrap(),
            glospace_core::full_profile_operations(&original).unwrap()
        );
        for out in [
            success(&path, &["preview", "imported"]),
            success(
                &path,
                &[
                    "apply",
                    "imported",
                    "--device-id",
                    "fixture",
                    "--profile",
                    "1",
                ],
            ),
        ] {
            for msg in [
                label,
                "brightness 45%",
                "speed 75%",
                "preserves the override tables",
            ] {
                assert!(out.contains(msg), "{out}");
            }
        }
        success(
            &path,
            &[
                command,
                "imported",
                "--color",
                "1234FF",
                "--brightness",
                "0",
                "--speed",
                "75",
            ],
        );
        let bytes = std::fs::read(&path).unwrap();
        let dry = success(
            &path,
            &[
                "apply",
                "imported",
                "--device-id",
                "fixture",
                "--profile",
                "1",
            ],
        );
        assert!(
            dry.contains("CORE brightness 0%")
                && dry.contains("manual Apply")
                && dry.contains("no HID access"),
            "{dry}"
        );
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
        let wrong_layout = portable.replace(r#""iso""#, r#""ansi""#);
        assert_ne!(wrong_layout, portable);
        assert!(Preset::from_json(&wrong_layout).is_err());
    }
}

#[test]
fn waves_round_trip_with_one_manual_operation_for_expanded_range() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("profiles.json");
    let mut config = AppConfig::default();
    let original = config.ensure_device("fixture", KeyboardLayout::Iso).clone();
    config.save(&path).unwrap();
    for (command, id, label) in [
        ("set-wave-1", "wave1", "Wave #1"),
        ("set-wave-2", "wave2", "Wave #2"),
    ] {
        success(&path, &["create", id, label, "--kind", "lighting"]);
        success(
            &path,
            &[
                command,
                id,
                "--color",
                "1234FF",
                "--brightness",
                "41",
                "--core-brightness",
                "--speed",
                "74",
            ],
        );
        let export = dir.path().join(format!("{id}.json"));
        let file = export.to_str().unwrap();
        success(&path, &["export", id, file]);
        let imported = format!("{id}-copy");
        success(&path, &["import", &imported, file]);
        success(
            &path,
            &[
                "assign",
                &imported,
                "--device-id",
                "fixture",
                "--profile",
                "1",
            ],
        );
        let saved = AppConfig::load(&path).unwrap();
        assert_eq!(saved.presets[id], saved.presets[&imported]);
        assert_eq!(saved.device("fixture").unwrap(), &original);
        assert!(matches!(
            preset_operations(&saved.presets[&imported], 0, 0)
                .unwrap()
                .as_slice(),
            [glospace_core::HardwareOperation::SetWaveLighting(_)]
        ));
        let mut wrong_layout = saved.presets[id].clone();
        wrong_layout.layout = KeyboardLayout::Ansi;
        assert!(wrong_layout.validate().is_err());
        let before = std::fs::read(&path).unwrap();
        let args = [
            "apply",
            &imported,
            "--device-id",
            "fixture",
            "--profile",
            "1",
        ];
        let out = success(&path, &args);
        for expected in [
            label,
            "45%",
            "75%",
            "preserves the override tables",
            "One keybed report replaces the base effect",
            "no HID access",
        ] {
            assert!(out.contains(expected), "{out}");
        }
        assert_eq!(std::fs::read(&path).unwrap(), before);
        success(
            &path,
            &[
                command,
                &imported,
                "--color",
                "00FF00",
                "--brightness",
                "45",
                "--speed",
                "25",
            ],
        );
        let before = std::fs::read(&path).unwrap();
        let dry = success(&path, &args);
        assert!(
            dry.contains("CORE brightness 40%")
                && dry.contains("gain 45/100")
                && dry.contains("manual Apply")
                && dry.contains("no HID access"),
            "{dry}"
        );
        assert_eq!(std::fs::read(&path).unwrap(), before);
    }
}

#[test]
fn patterns_round_trip_and_plan_one_report_for_expanded_range() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("profiles.json");
    for (command, label, wire) in [
        ("set-spiraling-wave", "Spiraling Wave", "04"),
        ("set-fast-run-without-trace", "Fast Run Without Trace", "0A"),
        ("set-matrix-2", "Matrix 2", "0B"),
        ("set-matrix-3", "Matrix 3", "0C"),
        ("set-digital-times", "Digital Times", "0F"),
        ("set-kamehemeha", "Kamehemeha", "10"),
        ("set-pingpong", "Pingpong", "11"),
    ] {
        success(&path, &["create", command, label, "--kind", "lighting"]);
        success(
            &path,
            &[
                command,
                command,
                "--color",
                "1234FF",
                "--brightness",
                "41",
                "--core-brightness",
                "--speed",
                "74",
            ],
        );
        let file = dir.path().join(format!("{command}.json"));
        success(&path, &["export", command, file.to_str().unwrap()]);
        let imported = format!("{command}-copy");
        success(&path, &["import", &imported, file.to_str().unwrap()]);
        let saved = AppConfig::load(&path).unwrap();
        assert_eq!(saved.presets[command], saved.presets[&imported]);
        let mut ansi = saved.presets[command].clone();
        ansi.layout = KeyboardLayout::Ansi;
        assert!(ansi.validate().is_err());
        let before = std::fs::read(&path).unwrap();
        let preview = success(&path, &["preview", &imported]);
        assert!(
            preview.contains(label)
                && preview.contains("brightness 45%")
                && preview.contains("speed 75%")
        );
        assert!(preview.contains(&format!("manual Apply [07, {wire},")));
        assert!(matches!(
            preset_operations(&saved.presets[&imported], 0, 0)
                .unwrap()
                .as_slice(),
            [glospace_core::HardwareOperation::SetPatternLighting(_)]
        ));
        let args = [
            "apply",
            &imported,
            "--profile",
            "1",
            "--device-id",
            "fixture",
        ];
        let dry_run = success(&path, &args);
        assert!(dry_run.contains("One keybed report") && dry_run.contains("no HID access"));
        assert_eq!(std::fs::read(&path).unwrap(), before);
        success(
            &path,
            &[
                command,
                &imported,
                "--color",
                "1234FF",
                "--brightness",
                "45",
                "--speed",
                "25",
            ],
        );
        let before = std::fs::read(&path).unwrap();
        let dry = success(&path, &args);
        assert!(
            dry.contains("CORE brightness 40%")
                && dry.contains("gain 45/100")
                && dry.contains("manual Apply")
                && dry.contains("no HID access"),
            "{dry}"
        );
        assert_eq!(std::fs::read(&path).unwrap(), before);
    }
}

#[test]
fn catalogue_round_trips_and_only_validated_reports_can_be_planned() {
    use glospace_core::{presets::PatternEffect, HardwareOperation};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("profiles.json");
    for (command, label, prefix) in [
        ("set-off", "Off", "00, 0A, 0C, 08"),
        ("set-glorious-mode", "Glorious Mode", "01, 05, 09, 08"),
        ("set-acid-mode", "Acid Mode", "05, 05, 09, 08"),
        ("set-rainbow", "Rainbow", "0D, 05, 09, 08"),
        ("set-heartbeat-sensor", "Heartbeat Sensor", "0E, 05, 09, 08"),
        ("set-surmount", "Surmount", "12, 05, 09, 09"),
    ] {
        success(&path, &["create", command, label, "--kind", "lighting"]);
        let mut args = vec![command, command];
        if command != "set-off" {
            args.extend(["--brightness", "41", "--core-brightness", "--speed", "74"]);
        }
        if command == "set-surmount" {
            args.extend(["--color", "1234FF"]);
        }
        success(&path, &args);
        let file = dir.path().join(format!("{command}.json"));
        success(&path, &["export", command, file.to_str().unwrap()]);
        let copy = format!("{command}-copy");
        success(&path, &["import", &copy, file.to_str().unwrap()]);
        let saved = AppConfig::load(&path).unwrap();
        let preset = &saved.presets[&copy];
        assert_eq!(preset, &saved.presets[command]);
        let mut ansi = preset.clone();
        ansi.layout = KeyboardLayout::Ansi;
        assert!(ansi.validate().is_err());
        let before = std::fs::read(&path).unwrap();
        let preview = success(&path, &["preview", &copy]);
        let blocked = command == "set-surmount";
        let action = if blocked {
            "offline keybed"
        } else {
            "manual Apply"
        };
        assert!(
            preview.contains(label) && preview.contains(&format!("{action} [07, {prefix}")),
            "{preview}"
        );
        assert_eq!(preview.contains("brightness 45%"), command != "set-off");
        assert_eq!(preview.contains("speed 75%"), command != "set-off");
        let apply = ["apply", &copy, "--device-id", "fixture", "--profile", "1"];
        let dry_run = success(&path, &apply);
        assert!(dry_run.contains("no HID access"));
        let ops = preset_operations(preset, 0, 0);
        if blocked {
            assert!(ops.unwrap_err().contains("Physical Apply is disabled"));
            let denied = run(&path, &[&apply[..], &["--confirm"]].concat());
            let err = String::from_utf8_lossy(&denied.stderr);
            assert!(
                !denied.status.success()
                    && err.contains("Physical Apply is disabled")
                    && !err.contains("TX ["),
                "{err}"
            );
        } else {
            assert!(matches!(
                ops.unwrap().as_slice(),
                [HardwareOperation::SetBuiltinLighting(_)]
            ));
            assert!(dry_run.contains("One keybed report") && dry_run.contains("override tables"));
        }
        if command != "set-surmount" {
            assert!(!run(&path, &[&args[..], &["--color", "FFFFFF"]].concat())
                .status
                .success());
        }
        if command == "set-off" {
            for field in ["--speed", "--brightness"] {
                assert!(!run(&path, &[command, command, field, "40"])
                    .status
                    .success());
            }
        } else {
            let i = args.iter().position(|v| *v == "--speed").unwrap();
            args[i + 1] = "0";
            assert!(!run(&path, &args).status.success());
        }
        assert_eq!(std::fs::read(&path).unwrap(), before);
    }
    for effect in [
        glospace_core::presets::PaletteEffect::GloriousMode,
        glospace_core::presets::PaletteEffect::AcidMode,
        glospace_core::presets::PaletteEffect::Rainbow,
        glospace_core::presets::PaletteEffect::HeartbeatSensor,
    ] {
        assert!(
            HardwareOperation::SetBuiltinLighting(effect.preview(45, 25).unwrap())
                .validate()
                .is_ok()
        );
    }
    let effect = PatternEffect::Surmount.preview([1, 2, 3], 45, 75).unwrap();
    assert!(HardwareOperation::SetPatternLighting(effect)
        .validate()
        .is_err());
}

#[test]
fn catalogue_import_rejects_hidden_controls() {
    use glospace_core::presets::PresetLighting;
    for invalid in [
        r#"{"scope":"off","speed":50}"#,
        r#"{"scope":"off","brightness":0}"#,
        r#"{"scope":"rainbow","color":{"rgb":[1,2,3],"brightness":50},"speed":25,"brightness":50}"#,
        r#"{"scope":"heartbeat_sensor","speed":25,"brightness":50,"multicolor":false}"#,
        r#"{"scope":"surmount","speed":25,"brightness":50}"#,
    ] {
        assert!(
            serde_json::from_str::<PresetLighting>(invalid).is_err(),
            "{invalid}"
        );
    }
}

#[test]
fn monotonic_and_core_presets_round_trip_without_reinterpreting_raw_levels() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("profiles.json");
    success(&path, &["create", "lamp", "Lamp", "--kind", "lighting"]);
    for (id, request, compat, raw, level, gain) in [
        ("bright", "100", false, 95, "13", "100"),
        ("legacy", "100", true, 100, "14", "71"),
        ("noncanonical", "96", true, 96, "14", "71"),
        ("dark", "0", false, 0, "00", "0"),
        ("minimum", "1", false, 5, "01", "10"),
    ] {
        let file = dir.path().join(format!("{id}.json"));
        let file = file.to_str().unwrap();
        let mut args = vec![
            "set-wave-1",
            "lamp",
            "--brightness",
            request,
            "--color",
            "00CBFF",
            "--speed",
            "0",
        ];
        if compat {
            args.push("--core-brightness");
        }
        success(&path, &args);
        success(&path, &["export", "lamp", file]);
        let json: serde_json::Value =
            serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
        assert_eq!(json["preset"]["lighting"]["color"]["brightness"], raw);
        success(&path, &["import", id, file]);
        let before = std::fs::read(&path).unwrap();
        let text = success(
            &path,
            &["apply", id, "--device-id", "fixture", "--profile", "1"],
        );
        assert!(
            text.contains(&format!(
                "manual Apply [07, 02, 14, {level}, 09, 00, CB, FF"
            )) && text.contains(&format!("gain {gain}/100"))
                && text.contains("no HID access"),
            "{text}"
        );
        assert_eq!(std::fs::read(&path).unwrap(), before);
    }
    let text = success(
        &path,
        &[
            "set-glorious-mode",
            "lamp",
            "--brightness",
            "100",
            "--speed",
            "50",
        ],
    );
    assert!(text.contains("CORE brightness 95%") && text.contains("speed 50%"));
    let preview = success(
        &path,
        &["apply", "lamp", "--device-id", "fixture", "--profile", "1"],
    );
    assert!(
        preview.contains("manual Apply [07, 01, 0A, 13")
            && preview.contains("no HID access")
            && preview.contains("--confirm"),
        "{preview}"
    );
    let saved = AppConfig::load(&path).unwrap();
    assert_eq!(
        preset_operations(&saved.presets["lamp"], 0, 0)
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn solid_dry_run_changes_only_the_keybed_scale_and_keeps_side_units() {
    for (target, core, expected) in [
        ("keybed", false, "--brightness 95 --core-brightness"),
        ("keybed", true, "--brightness 100 --core-brightness"),
        ("both", false, "estimated base gain 100/100"),
        ("side", false, "CORE side level 20/20"),
    ] {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_glospace-cli"));
        cmd.args([
            "--trace-hid",
            "--device-path",
            "/not-a-device",
            "set-zone-lighting",
            "--target",
            target,
            "--color",
            "00CBFF",
            "--brightness",
            "100",
        ]);
        if core {
            cmd.arg("--core-brightness");
        }
        let result = cmd.output().unwrap();
        let text = String::from_utf8_lossy(&result.stdout);
        assert!(
            result.status.success()
                && result.stderr.is_empty()
                && text.contains(expected)
                && text.contains("no HID access"),
            "{text}"
        );
    }
}

#[test]
fn static_composition_preserves_sources_and_defaults_to_dry_run() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("profiles.json");
    success(&path, &["create", "dual", "Dual", "--kind", "lighting"]);
    let mut args = [
        "set-composition",
        "dual",
        "--keybed",
        "ff00ff",
        "--keybed-brightness",
        "40",
        "--outer",
        "00cbff",
        "--outer-brightness",
        "45",
    ];
    let result = success(&path, &args);
    assert!(
        result.contains("81 generated keys #660066") && result.contains("#005B72"),
        "{result}"
    );
    success(
        &path,
        &[
            "set-composition-key",
            "dual",
            "KeyA",
            "--color",
            "ff0000",
            "--brightness",
            "50",
        ],
    );
    assert!(success(
        &path,
        &["set-composition-key", "dual", "KeyA", "--color", "ff0001"]
    )
    .contains("Custom KeyA #800001"));
    args[3] = "0000ff";
    args[9] = "100";
    let edited = success(&path, &args);
    assert!(
        edited.contains("80 generated keys #000066")
            && edited.contains("Custom KeyA #800001")
            && edited.contains("gain 100%")
    );
    assert!(success(&path, &[&args[..], &["--core-brightness"]].concat()).contains("gain 71%"));
    let file = dir.path().join("dual.json");
    success(&path, &["export", "dual", file.to_str().unwrap()]);
    success(&path, &["import", "copy", file.to_str().unwrap()]);
    assert_eq!(
        success(&path, &["preview", "dual"]),
        success(&path, &["preview", "copy"])
    );
    let before = std::fs::read(&path).unwrap();
    let apply = ["apply", "dual", "--device-id", "fixture", "--profile", "1"];
    let dry_run = success(&path, &apply);
    for line in [
        "no HID access",
        "--confirm",
        "both strips and badge",
        "9 color + 3 mode pages",
        "entire override table",
        "Custom KeyA #800001",
    ] {
        assert!(dry_run.contains(line), "{dry_run}");
    }
    assert_eq!(
        preset_operations(&AppConfig::load(&path).unwrap().presets["dual"], 0, 0)
            .unwrap()
            .len(),
        2
    );
    for key in ["84", "158", "EncoderClick", "LeftStrip", "RightStrip"] {
        assert!(!run(
            &path,
            &["set-composition-key", "dual", key, "--color", "ff0000"]
        )
        .status
        .success());
    }
    assert!(!run(&path, &["set-off", "dual"]).status.success());
    assert_eq!(std::fs::read(&path).unwrap(), before);
    assert!(
        success(&path, &["set-composition-key", "dual", "KeyA", "--remove"])
            .contains("81 generated keys")
    );
    assert!(success(&path, &["preview", "copy"]).contains("Custom KeyA #800001"));
}

#[test]
fn composition_modes_and_badge_round_trip_without_accessing_hid() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("profiles.json");
    success(&path, &["create", "dual", "Dual", "--kind", "lighting"]);
    let apply = ["apply", "dual", "--device-id", "fixture", "--profile", "1"];
    success(
        &path,
        &["set-override", "dual", "Badge", "--color", "FF0000"],
    );
    let report = success(&path, &apply);
    assert!(
        report.contains("slot 84")
            && report.contains("--key 84:FF0000:100")
            && report.contains("no HID access")
    );
    assert!(!report.contains("--key 158:") && !report.contains("set-zone-lighting"));
    let base = [
        "set-composition",
        "dual",
        "--keybed",
        "FF00FF",
        "--keybed-brightness",
        "40",
        "--outer",
        "1234FF",
        "--outer-brightness",
        "50",
    ];
    success(&path, &base);
    success(
        &path,
        &["set-composition-key", "dual", "KeyA", "--color", "FF0000"],
    );
    let anim = [&base[..], &["--outer-breathing-speed", "74"]].concat();
    success(&path, &anim);
    // Editing defaults leaves mode intact.
    success(&path, &base);
    let before = std::fs::read(&path).unwrap();
    let report = success(&path, &apply);
    for text in [
        "Custom Badge #FF0000",
        "80 generated keys",
        "Custom KeyA #FF0000",
        "outer Breathing",
        "effective speed 75%",
        "gain 50%",
        "no HID access",
        "--confirm",
    ] {
        assert!(report.contains(text), "{report}");
    }
    for bad in [
        [&base[..], &["--outer-breathing-speed", "101"]].concat(),
        [&anim[..], &["--outer-solid"]].concat(),
        vec![
            "set-override",
            "dual",
            "Badge",
            "--color",
            "000000",
            "--brightness",
            "101",
        ],
    ] {
        assert!(!run(&path, &bad).status.success());
    }
    assert_eq!(std::fs::read(&path).unwrap(), before);
    let file = dir.path().join("saved.json");
    success(&path, &["export", "dual", file.to_str().unwrap()]);
    success(&path, &["import", "copy", file.to_str().unwrap()]);
    assert_eq!(
        success(&path, &["preview", "dual"]),
        success(&path, &["preview", "copy"])
    );
    assert!(
        success(&path, &["set-override", "dual", "Badge", "--remove"])
            .contains("both strips and badge")
    );
    let solid = success(&path, &[&base[..], &["--outer-solid"]].concat());
    assert!(
        solid.contains("shared solid")
            && solid.contains("Custom KeyA")
            && !solid.contains("Breathing")
    );
    assert!(success(&path, &["preview", "copy"]).contains("Custom Badge"));
}

#[test]
fn outer_palette_edits_preserve_static_keys_badge_and_inactive_color() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("profiles.json");
    success(&path, &["create", "dual", "Dual", "--kind", "lighting"]);
    let palette = |effect| {
        [
            "set-outer-palette",
            "dual",
            "--effect",
            effect,
            "--brightness",
            "50",
            "--speed",
            "74",
        ]
    };
    assert!(!run(&path, &palette("rainbow")).status.success());
    let base = [
        "set-composition",
        "dual",
        "--keybed",
        "FF00FF",
        "--keybed-brightness",
        "40",
        "--outer",
        "1234FF",
        "--outer-brightness",
        "50",
    ];
    success(
        &path,
        &[&base[..], &["--outer-breathing-speed", "0"]].concat(),
    );
    for name in ["KeyA", "Badge"] {
        success(&path, &["set-override", "dual", name, "--color", "FF0000"]);
    }
    for (mode, label) in [
        ("acid-mode", "Acid Mode"),
        ("rainbow", "Rainbow"),
        ("glorious-mode", "Glorious Mode"),
        ("heartbeat-sensor", "Heartbeat Sensor"),
    ] {
        success(&path, &palette(mode));
        success(&path, &base);
        let report = success(
            &path,
            &["apply", "dual", "--device-id", "fixture", "--profile", "1"],
        );
        for word in [
            label,
            "gain 50%",
            "effective speed 75%",
            "Custom Badge #FF0000",
            "Custom KeyA #FF0000",
            "no HID access",
            "then starts outer",
            "--confirm",
        ] {
            assert!(report.contains(word), "{report}");
        }
        assert!(!report.contains("outer Breathing"));
        let file = dir.path().join(format!("{mode}.json"));
        success(&path, &["export", "dual", file.to_str().unwrap()]);
        success(&path, &["import", mode, file.to_str().unwrap()]);
        assert_eq!(
            success(&path, &["preview", mode]),
            success(&path, &["preview", "dual"])
        );
    }
    let before = std::fs::read(&path).unwrap();
    assert!(!run(&path, &palette("off")).status.success());
    assert_eq!(std::fs::read(&path).unwrap(), before);
    let solid = success(&path, &[&base[..], &["--outer-solid"]].concat());
    assert!(solid.contains("shared solid") && solid.contains("#1234FF"));
}

#[test]
fn outer_effect_preview_and_mode_changes_keep_custom_entries() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("profiles.json");
    success(&path, &["create", "dual", "Dual", "--kind", "lighting"]);
    let base = [
        "set-composition",
        "dual",
        "--keybed",
        "ff00ff",
        "--keybed-brightness",
        "40",
        "--outer",
        "1234ff",
        "--outer-brightness",
        "50",
    ];
    success(&path, &base);
    for id in ["KeyA", "Badge"] {
        success(&path, &["set-override", "dual", id, "--color", "FF0000"]);
    }
    let apply = ["apply", "dual", "--profile", "1", "--device-id", "fixture"];
    for (mode, label) in [
        ("wave-1", "Wave #1"),
        ("wave-2", "Wave #2"),
        ("spiraling-wave", "Spiraling Wave"),
        ("matrix-2", "Matrix 2"),
        ("matrix-3", "Matrix 3"),
        ("pingpong", "Pingpong"),
        ("kamehemeha", "Kamehemeha"),
        ("ripple-graff", "Ripple Graff"),
        ("fast-run-without-trace", "Fast Run Without Trace"),
        ("digital-times", "Digital Times"),
    ] {
        success(
            &path,
            &[
                "set-outer-palette",
                "dual",
                "--effect",
                "rainbow",
                "--speed",
                "75",
                "--brightness",
                "50",
            ],
        );
        success(
            &path,
            &[
                if mode == "wave-1" {
                    "set-outer-wave"
                } else {
                    "set-outer-effect"
                },
                "dual",
                "--effect",
                mode,
                "--color",
                "1234ff",
                "--speed",
                "74",
                "--brightness",
                "50",
            ],
        );
        success(&path, &base);
        let report = success(&path, &apply);
        for part in [
            label,
            "#1234FF",
            "Custom Badge #FF0000",
            "Custom KeyA #FF0000",
            "gain 50%",
            "effective speed 75%",
            "then starts outer",
            "no HID access",
        ] {
            assert!(report.contains(part), "{report}");
        }
        assert!(report.contains("--confirm"));
        let file = dir.path().join(format!("{mode}.json"));
        success(&path, &["export", "dual", file.to_str().unwrap()]);
        success(&path, &["import", mode, file.to_str().unwrap()]);
        assert_eq!(
            success(&path, &["preview", mode]),
            success(&path, &["preview", "dual"])
        );
    }
    success(
        &path,
        &[
            "set-outer-palette",
            "dual",
            "--effect",
            "glorious-mode",
            "--speed",
            "50",
            "--brightness",
            "50",
        ],
    );
    let report = success(&path, &apply);
    assert!(
        report.contains("effective speed 50%")
            && report.contains("--confirm")
            && report.contains("no HID access")
    );
    success(
        &path,
        &[&base[..], &["--outer-breathing-speed", "0"]].concat(),
    );
    assert!(success(&path, &apply).contains("outer Breathing"));
}

#[test]
fn breathing_edits_survive_conversion_export_and_require_confirmation() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("profiles.json");
    let file = dir.path().join("breathing.json");
    success(&path, &["create", "pulse", "Pulse", "--kind", "lighting"]);
    for bad in [
        &["--mode", "breathing"][..],
        &["--brightness", "25"],
        &["--remove", "--brightness", "25"],
        &["--color", "0000ff", "--mode", "3"],
        &["--remove", "--mode", "steady"],
    ] {
        assert!(!run(
            &path,
            &[&["set-override", "pulse", "KeyD"][..], bad].concat()
        )
        .status
        .success());
    }
    success(
        &path,
        &["set-override", "pulse", "KeyA", "--color", "ff0000"],
    );
    success(
        &path,
        &[
            "set-override",
            "pulse",
            "KeyD",
            "--mode",
            "breathing",
            "--color",
            "ff00ff",
            "--brightness",
            "25",
        ],
    );
    success(
        &path,
        &["set-override", "pulse", "KeyD", "--color", "0000ff"],
    );
    success(
        &path,
        &[
            "set-override",
            "pulse",
            "Badge",
            "--color",
            "ff6000",
            "--mode",
            "breathing",
        ],
    );
    for (brightness, peak) in [("50", "#000080"), ("25", "#000040")] {
        success(
            &path,
            &["set-override", "pulse", "KeyD", "--brightness", brightness],
        );
        assert!(success(&path, &["preview", "pulse"]).contains(&format!("{peak} · Breathing peak")));
    }
    let apply = ["apply", "pulse", "--profile", "1", "--device-id", "fixture"];
    for composed in [false, true] {
        if composed {
            success(
                &path,
                &[
                    "set-composition",
                    "pulse",
                    "--keybed",
                    "ff00ff",
                    "--keybed-brightness",
                    "40",
                    "--outer",
                    "00cbff",
                    "--outer-brightness",
                    "45",
                ],
            );
            success(
                &path,
                &[
                    "set-outer-palette",
                    "pulse",
                    "--effect",
                    "rainbow",
                    "--speed",
                    "75",
                    "--brightness",
                    "50",
                ],
            );
        }
        let report = success(&path, &apply);
        for word in [
            "Custom KeyA #FF0000 · steady",
            "Custom KeyD #000040 · Breathing peak",
            "Custom Badge #FF6000 · Breathing peak",
            "no HID access",
            "Per-key Breathing",
            "--confirm",
            "entire override table",
        ] {
            assert!(report.contains(word), "{report}");
        }
        assert!(!report.contains("set-per-key-lighting"));
    }
    success(&path, &["export", "pulse", file.to_str().unwrap()]);
    success(&path, &["import", "copy", file.to_str().unwrap()]);
    assert_eq!(
        success(&path, &["preview", "pulse"]),
        success(&path, &["preview", "copy"])
    );
    success(
        &path,
        &["set-override", "pulse", "KeyD", "--mode", "steady"],
    );
    let report = success(&path, &apply);
    assert!(report.contains("Custom KeyD #000040 · steady") && report.contains("--confirm"));
    success(&path, &["set-override", "pulse", "Badge", "--remove"]);
    let report = success(&path, &apply);
    assert!(report.contains("then starts outer Rainbow") && report.contains("--confirm"));
}

#[test]
fn mapping_preview_and_confirmation_never_reach_device_discovery() {
    use glospace_core::{
        mapping::{Action, BLOCKED},
        presets::PresetKind,
    };
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.json");
    let mut config = AppConfig::default();
    let mut preset = Preset::empty("Navigation", KeyboardLayout::Iso);
    preset.kind = PresetKind::Mapping;
    preset
        .bindings
        .insert("F12".into(), Action::decode([0, 0, 74, 0]));
    preset.bindings.insert(
        "KeyA".into(),
        Action::ModTap {
            tap: 4,
            hold: 225,
            timeout_ms: 201,
        },
    );
    preset.bindings.insert(
        "KeyQ".into(),
        Action::Toggle {
            usage: 20,
            style: glospace_core::mapping::advanced::ToggleStyle::Hold,
        },
    );
    preset.bindings.insert(
        "KeyD".into(),
        Action::Dks {
            threshold_hundredths: 155,
            stages: [
                Some(glospace_core::mapping::advanced::Stroke {
                    usage: 4,
                    continuous: false,
                }),
                None,
                None,
                None,
            ],
        },
    );
    config.insert_preset("nav", preset).unwrap();
    config.save(&path).unwrap();
    let before = std::fs::read(&path).unwrap();
    let mut args = vec![
        "apply",
        "nav",
        "--device-id",
        "fixture",
        "--profile",
        "2",
        "--layer",
        "3",
    ];
    let result = success(&path, &args);
    assert!(result.contains("1.55 mm requested → 1.6 mm") && result.contains("0x1A mode 2"));
    assert!(result.contains("105 ticks") && result.contains("0x1A mode 4"));
    assert!(result.contains("F12 → Home") && result.contains("13, 01, 4E, 02"));
    args.push("--confirm");
    let result = run(&path, &args);
    assert!(!result.status.success());
    let error = String::from_utf8_lossy(&result.stderr);
    assert!(
        error.contains(BLOCKED) && !error.contains("TX ["),
        "{error}"
    );
    assert_eq!(before, std::fs::read(&path).unwrap());
}

#[test]
fn protected_travel_is_rejected_before_hid_and_before_saving_any_category() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("profiles.json");
    let mut config = AppConfig::default();
    config
        .ensure_device("fixture", KeyboardLayout::Iso)
        .layer_mut()
        .bindings
        .insert(
            "KeyW".into(),
            glospace_core::mapping::Action::ModTap {
                tap: 4,
                hold: 225,
                timeout_ms: 100,
            },
        );
    config.save(&path).unwrap();
    let original = std::fs::read(&path).unwrap();
    let mut args = vec!["apply", "fps", "--device-id", "fixture", "--profile", "1"];
    assert!(success(&path, &args).contains("KeyW has a protected binding"));
    args.push("--confirm");
    let result = run(&path, &args);
    assert!(!result.status.success());
    let reason = String::from_utf8_lossy(&result.stderr);
    assert!(
        reason.contains("KeyW has a protected binding") && !reason.contains("TX ["),
        "{reason}"
    );
    assert_eq!(original, std::fs::read(&path).unwrap());
}
