// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
//! Subprocess regression checks: never select or write to real hardware.
use glospace_core::{
    full_profile_operations,
    model::{AppConfig, KeyboardLayout},
};
use std::process::Command;

fn cli() -> Command {
    Command::new(env!("CARGO_BIN_EXE_glospace-cli"))
}

#[test]
fn blocked_polling_requests_fail_before_hid_access() {
    for rate in [125, 250, 500, 1000] {
        let result = cli()
            .args([
                "--trace-hid",
                "--device-path",
                "/not-a-device",
                "set-polling-rate",
                "--rate",
                &rate.to_string(),
                "--profile",
                "0",
            ])
            .output()
            .unwrap();
        assert!(!result.status.success());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(
            error.contains(&format!("InvalidPollingRate({rate})")),
            "{error}"
        );
        assert!(!error.contains("TX ["));
        assert!(!error.contains("Invalid or unavailable HID device path"));
        assert!(result.stdout.is_empty());
    }
}

#[test]
fn help_matches_distribution_and_does_not_advertise_blocked_writers() {
    let output = cli().arg("--help").output().unwrap();
    assert!(output.status.success());
    let help = String::from_utf8(output.stdout).unwrap();
    assert_eq!(
        help.contains("Hardware changes are disabled"),
        !glospace_protocol::shared_solid_enabled()
    );
    for command in ["recover", "shared-solid-notice"] {
        assert_eq!(
            help.split_whitespace().any(|token| token == command),
            glospace_protocol::shared_solid_enabled(),
            "{command}"
        );
    }
    for command in [
        "set-profile",
        "set-actuation",
        "set-lighting",
        "calibrate",
        "firmware-download",
        "reset",
    ] {
        assert_eq!(
            help.split_whitespace().any(|token| token == command),
            glospace_protocol::MANUAL_CONFIGURATION,
            "{command}"
        );
    }
    assert_eq!(
        glospace_protocol::require_manual_configuration().is_ok(),
        glospace_protocol::MANUAL_CONFIGURATION
    );
}

#[test]
fn full_replay_stops_before_config_or_hid() {
    let result = cli()
        .args([
            "--trace-hid",
            "apply-saved",
            "--device-id",
            "fixture",
            "--config",
            "/not-a-config",
        ])
        .output()
        .unwrap();
    assert!(!result.status.success());
    let error = String::from_utf8_lossy(&result.stderr);
    assert!(error.contains("replay is disabled"), "{error}");
    assert!(!error.contains("TX ["));
}

#[test]
fn dry_run_matches_shared_gui_plan_without_opening_hid_or_editing_config() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("profiles.json");
    for layout in [KeyboardLayout::Iso, KeyboardLayout::Ansi] {
        for profile in 0..3 {
            for layer in 0..3 {
                let mut config = AppConfig::default();
                let settings = config.ensure_device("test-device", layout);
                settings.selected_profile = profile;
                settings.selected_layer = layer;
                let expected = full_profile_operations(settings)
                    .unwrap()
                    .iter()
                    .map(|operation| operation.description())
                    .collect::<Vec<_>>()
                    .join("\n");
                assert!(!expected.contains("calibrat"));
                config.save(&path).unwrap();
                let original = std::fs::read(&path).unwrap();
                let result = cli()
                    .args([
                        "--trace-hid",
                        "--device-path",
                        "/not-a-device",
                        "apply-saved",
                        "--device-id",
                        "test-device",
                        "--dry-run",
                        "--config",
                    ])
                    .arg(&path)
                    .output()
                    .unwrap();
                assert!(
                    result.status.success(),
                    "{}",
                    String::from_utf8_lossy(&result.stderr)
                );
                assert_eq!(
                    String::from_utf8(result.stdout).unwrap().trim_end(),
                    expected
                );
                assert!(result.stderr.is_empty());
                assert_eq!(std::fs::read(&path).unwrap(), original);
            }
        }
    }
}

#[test]
fn malformed_config_and_invalid_firmware_checksum_fail_without_hardware() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("profiles.json");
    std::fs::write(&path, b"invalid json").unwrap();
    let result = cli()
        .args([
            "apply-saved",
            "--device-id",
            "test-device",
            "--dry-run",
            "--config",
        ])
        .arg(&path)
        .output()
        .unwrap();
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("Invalid profile config"));
    assert_eq!(std::fs::read(&path).unwrap(), b"invalid json");
    let result = cli()
        .args([
            "firmware-verify",
            "--file",
            "/not-an-artifact",
            "--sha256",
            "bad",
        ])
        .output()
        .unwrap();
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("64 hexadecimal"));
    assert!(!cli()
        .arg("firmware-flash")
        .output()
        .unwrap()
        .status
        .success());
}

#[test]
fn firmware_inspection_and_simulation_are_offline_and_read_only() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("firmware.txt");
    std::fs::write(&path, b"synthetic fixture only").unwrap();
    let output = cli()
        .args([
            "--trace-hid",
            "--device-path",
            "/not-a-device",
            "firmware-inspect",
            "--target-product-id",
            "GMMK3PROHE75WiredISO",
            "--target-pcb-revision",
            "owner-supplied",
            "--file",
        ])
        .arg(&path)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["flashing_allowed"], false);
    assert_eq!(report["vendor_authenticity_verified"], false);
    assert!(report["recognized_reference"].is_null());
    assert_eq!(report["static_version_evidence"], serde_json::json!([]));
    let admission = &report["admission"];
    assert_eq!(
        admission["requested_target"]["pcb_revision"],
        "owner-supplied"
    );
    assert_eq!(admission["pcb_revision"]["status"], "unknown");
    assert_eq!(admission["scope"], "unrecognized");
    assert_eq!(admission["execution_authorized"], false);
    assert!(!admission["blockers"].as_array().unwrap().is_empty());
    assert_eq!(std::fs::read(&path).unwrap(), b"synthetic fixture only");
    let output = cli()
        .args([
            "--trace-hid",
            "--device-path",
            "/not-a-device",
            "firmware-simulate",
        ])
        .output()
        .unwrap();
    assert!(output.status.success());
    assert!(output.stderr.is_empty());
    let reports: Vec<serde_json::Value> = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(reports.len(), 8);
    assert!(reports
        .iter()
        .all(|r| r["simulation_only"] == true && r["live_flashing_allowed"] == false));
}

#[test]
fn transfer_fragment_simulation_never_initializes_hid_or_verifies_installation() {
    let output = cli()
        .args([
            "--trace-hid",
            "--device-path",
            "/not-a-device",
            "firmware-simulate",
            "--transfer-fragments",
        ])
        .output()
        .unwrap();
    assert!(output.status.success());
    assert!(output.stderr.is_empty());
    let reports: Vec<serde_json::Value> = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(reports.len(), 21);
    for report in &reports {
        assert_eq!(report["simulation_only"], true);
        assert_eq!(report["responses_are_synthetic"], true);
        assert_eq!(report["installation_verified"], false);
        assert_eq!(report["compatibility_verified"], false);
        assert_eq!(report["authenticity_verified"], false);
        assert_eq!(report["live_flashing_allowed"], false);
    }
    assert!(reports
        .iter()
        .any(|r| r["outcome"] == "VendorBoundsFailure"));
    assert!(reports.iter().any(|r| r["outcome"] == "Disconnected"));
}

#[test]
fn invalid_local_pe_and_checksum_never_fall_through_to_hid() {
    let file = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(file.path(), b"MZ invalid PE").unwrap();
    for extra in [vec![], vec!["--expected-sha256", "bad"]] {
        let result = cli()
            .args([
                "--trace-hid",
                "--device-path",
                "/not-a-device",
                "firmware-inspect",
                "--file",
            ])
            .arg(file.path())
            .args(extra)
            .output()
            .unwrap();
        assert!(!result.status.success());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(
            error.contains("Truncated PE") || error.contains("64 hexadecimal"),
            "{error}"
        );
        assert!(!error.contains("TX ["));
        assert!(!error.contains("HID device path"));
    }
}

#[test]
fn native_engine_mode_has_only_memory_endpoints() {
    let output = cli()
        .args([
            "--trace-hid",
            "--device-path",
            "/not-a-device",
            "firmware-simulate",
            "--engine",
        ])
        .output()
        .unwrap();
    assert!(output.status.success());
    assert!(output.stderr.is_empty());
    let reports: Vec<serde_json::Value> = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(reports.len(), 5);
    assert!(reports
        .iter()
        .all(|r| r["simulation_only"] == true && r["live_flashing_allowed"] == false));
    assert_eq!(
        reports
            .iter()
            .filter(|r| r["logical_update_complete"] == true)
            .count(),
        1
    );
    assert_eq!(reports[0]["components"][2]["blocks_completed"], 536);
    for rejected in ["--flash", "--transfer-fragments"] {
        assert!(!cli()
            .args(["firmware-simulate", "--engine", rejected])
            .output()
            .unwrap()
            .status
            .success());
    }
}

#[test]
fn release_record_cli_shows_scoped_attestation_and_rejects_ambiguous_sidecars() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/fixtures/release-metadata");
    let run = |extra: &[&str]| {
        cli()
            .current_dir(&dir)
            .args([
                "--device-path",
                "/not-a-device",
                "--trace-hid",
                "firmware-inspect",
                "--file",
                "artifact.txt",
                "--target-product-id",
                "fixture-board",
                "--target-pcb-revision",
                "rev-A",
                "--release-record",
                "review.record",
            ])
            .args(extra)
            .output()
            .unwrap()
    };
    let good = run(&["--target-loaders", "keyboard-L1,radio-L1,led-L1"]);
    assert!(
        good.status.success() && good.stderr.is_empty(),
        "{:?}",
        good
    );
    let parsed: serde_json::Value = serde_json::from_slice(&good.stdout).unwrap();
    let v = &parsed["admission"]["release_metadata"];
    assert_eq!(v["outcome"], "matched-offline-record");
    assert_eq!(v["fixture_only_authority"], true);
    assert_eq!(v["trusted_record"]["kind"], "compatibility-review");
    assert_eq!(parsed["vendor_authenticity_verified"], false);
    assert_eq!(parsed["admission"]["execution_authorized"], false);
    let missing = run(&[]);
    assert!(!missing.status.success());
    let parsed: serde_json::Value = serde_json::from_slice(&missing.stdout).unwrap();
    assert_eq!(
        parsed["admission"]["release_metadata"]["outcome"],
        "target-unknown"
    );
    let duplicate = run(&["--release-record", "another.record"]);
    assert!(!duplicate.status.success() && duplicate.stdout.is_empty());
}

#[test]
fn invalid_raw_targets_and_maintenance_stop_before_discovery() {
    for (args, reason) in [
        (
            vec!["set-per-key-lighting", "--key", "158:FF0000:100"],
            "Unsupported physical lighting slot",
        ),
        (
            vec![
                "set-per-key-lighting",
                "--key",
                "84:FF0000:100",
                "--key",
                "84:FFFFFF:40",
            ],
            "Duplicate physical lighting slot",
        ),
        (
            vec!["set-actuation", "--actuation", "1", "--key", "84"],
            "Unsupported physical HE key",
        ),
        (
            vec![
                "set-rapid-trigger",
                "--press",
                "0.2",
                "--release",
                "0.2",
                "--key",
                "158",
            ],
            "Unsupported physical HE key",
        ),
        (vec!["set-profile", "--profile", "3"], "Invalid profile"),
        (vec!["calibrate", "--stage", "9"], "Invalid calibration"),
    ] {
        let output = cli()
            .args(["--trace-hid", "--device-path", "/not-a-device"])
            .args(args)
            .output()
            .unwrap();
        let error = String::from_utf8_lossy(&output.stderr);
        assert!(
            !output.status.success() && error.contains(reason) && !error.contains("TX ["),
            "{error}"
        );
    }
}

#[test]
fn transaction_status_is_local_read_only_and_refuses_corrupt_records() {
    let tmp = tempfile::tempdir().unwrap();
    let command = || {
        cli()
            .env("HOME", tmp.path())
            .args([
                "--trace-hid",
                "--device-path",
                "/not-a-device",
                "transaction-status",
            ])
            .output()
            .unwrap()
    };
    let result = command();
    assert!(result.status.success());
    assert!(result.stderr.is_empty());
    assert!(String::from_utf8_lossy(&result.stdout).contains("unknown"));
    assert_eq!(std::fs::read_dir(tmp.path()).unwrap().count(), 0);
    let path = tmp.path().join(".local/state/glospace/342d-e3f0.json");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, "{").unwrap();
    let result = command();
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("transaction record"));
    assert_eq!(std::fs::read_to_string(path).unwrap(), "{");
}

#[test]
fn config_backup_preserves_original_version_and_does_not_clobber() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("legacy.json");
    let dest = dir.path().join("copy.json");
    let original = br#"{ "version":1, "profiles":[] }"#;
    std::fs::write(&path, original).unwrap();
    let backup = || {
        cli()
            .args(["--trace-hid", "config-backup", "--config"])
            .arg(&path)
            .arg("--output")
            .arg(&dest)
            .output()
            .unwrap()
    };
    let result = backup();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(result.stderr.is_empty());
    assert_eq!(std::fs::read(&dest).unwrap(), original);
    assert!(!backup().status.success());
    assert_eq!(std::fs::read(&path).unwrap(), original);
    assert_eq!(std::fs::read(&dest).unwrap(), original);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(&dest).unwrap().permissions().mode() & 0o077,
            0
        );
    }
}

#[test]
fn preview_refuses_preserving_paired_and_side_solid_before_discovery() {
    if glospace_protocol::MANUAL_CONFIGURATION {
        return;
    }
    for target in ["keybed", "both", "side"] {
        let result = cli()
            .args([
                "--trace-hid",
                "--device-path",
                "/not-a-device",
                "set-zone-lighting",
                "--target",
                target,
                "--color",
                "1234FF",
                "--brightness",
                "40",
                "--confirm",
            ])
            .output()
            .unwrap();
        let err = String::from_utf8_lossy(&result.stderr);
        assert!(!result.status.success());
        assert!(err.contains(glospace_protocol::OBSERVATION_ONLY), "{err}");
        assert!(!err.contains("TX ["));
    }
}

#[test]
fn solid_notice_and_recovery_work_on_local_files_only() {
    let tmp = tempfile::tempdir().unwrap();
    let run = |args: &[&str]| {
        let out = cli()
            .env("HOME", tmp.path())
            .env("XDG_RUNTIME_DIR", tmp.path())
            .args(["--trace-hid"])
            .args(args)
            .output()
            .unwrap();
        let text = |b| String::from_utf8(b).unwrap();
        (out.status.success(), text(out.stdout), text(out.stderr))
    };
    let state = tmp.path().join(".local/state/glospace");
    let (ok, shown, _) = run(&["shared-solid-notice"]);
    assert!(ok && shown.contains("settings can be lost") && !state.exists());
    assert!(run(&["shared-solid-notice", "--accept"]).0);
    assert_eq!(std::fs::read_dir(&state).unwrap().count(), 1);

    let enabled = glospace_protocol::shared_solid_enabled();
    let (ok, shown, err) = run(&["recover"]);
    assert_eq!(ok, enabled, "{err}");
    if enabled {
        assert!(shown.contains("Nothing to recover."));
    }
    // A stop from any other operation has no way out, whatever the policy.
    let record = r#"{"version":1,"device":1,"connection":1,"target":{"Pair":[0,0]},"first_command":8,"phase":"Ambiguous","selector_matched":false}"#;
    let file = state.join("342d-e3f0.json");
    std::fs::write(&file, record).unwrap();
    let (ok, _, err) = run(&["recover"]);
    assert!(!ok && !err.contains("TX ["));
    assert!(!enabled || err.contains("No reviewed recovery"), "{err}");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), record);
}
