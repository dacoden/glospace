// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
mod cli;
mod color;
mod presets;

use clap::Parser;
use cli::{Cli, Commands, DeviceListEntry};
use glospace_core::HardwareOperation as Op;
use glospace_protocol::{GmmkDevice, PerKeyLighting};
use hidapi::HidApi;

// Addressed raw commands retain zero-based selectors. Resolve exactly one
// endpoint and check saved switch ownership before the first active query.
fn manual(path: Option<&str>, target: Option<(u8, u8)>, ops: &[Op]) -> Result<(), String> {
    for op in ops {
        op.validate()?;
    }
    glospace_protocol::require_manual_configuration()?;
    let mut devices = glospace_core::discover_devices()?
        .into_iter()
        .filter(|d| path.is_none_or(|p| p == d.path));
    let device = devices
        .next()
        .ok_or("No matching supported device connected")?;
    if devices.next().is_some() {
        return Err("Select one keyboard with --device-path".into());
    }
    if let Some(pair) = target {
        let path = glospace_core::model::default_config_path();
        let config = glospace_core::model::AppConfig::load(&path)?;
        let _guard = config.lock_revision(&path)?;
        glospace_core::presets::apply_selected(&config, &device, pair, ops, &mut |_| {})?;
    } else {
        // Unaddressed operations intentionally affect the current context.
        glospace_core::backend::execute_selected(&device, ops)?;
    }
    Ok(())
}

/// Reads the device list, listens and asks. It sends no change.
fn recover() -> Result<(), String> {
    use glospace_core::{
        recovery::{Health, StoppedKeyboard},
        shared_solid::{restart_text, step_text, HEALTH, RECOVERED, RECOVERY_REASON},
        standing, Standing,
    };
    glospace_protocol::require_shared_solid()?;
    match standing().map_err(|e| e.to_string())? {
        Standing::Clear => {
            println!("Nothing to recover.");
            return Ok(());
        }
        Standing::InUse => return Err("Another GloSpace program is working. Wait for it.".into()),
        Standing::Stopped(stop) => println!("{}", stop.reason),
    }
    // Read from the start, so that nothing typed while waiting can answer a
    // question that was not shown yet.
    let (typed, lines) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        use std::io::IsTerminal;
        let mut input = std::io::stdin().lock();
        while let Some(line) = next_line(&mut input) {
            if !line.is_empty() {
                if typed.send(line).is_err() {
                    return;
                }
            } else if input.is_terminal() {
                // Ctrl-D while waiting. The questions can still be answered.
                std::thread::sleep(std::time::Duration::from_millis(100));
            } else {
                return;
            }
        }
    });
    let ask = |question| answer(&lines, question);
    let keyboard = StoppedKeyboard::lease()?;
    println!("{RECOVERY_REASON}");
    println!("Use another keyboard for this terminal, or answer after plugging it in again.");
    let mut last = None;
    let returned = keyboard.await_power_removal(&Default::default(), &mut |now| {
        let text = (now.restarted.map(restart_text), step_text(now.step));
        if last != Some(text) {
            if let Some(why) = text.0.filter(|_| last.is_none_or(|l| l.0 != text.0)) {
                println!("{why}");
            }
            println!("{}", text.1);
            last = Some(text);
        }
    })?;
    let health = Health {
        same_keyboard: ask(HEALTH[0])?,
        lights_went_out: ask(HEALTH[1])?,
        works_normally: ask(HEALTH[2])?,
    };
    println!("Checking for about 10 seconds. Leave Fn, profile and knob controls alone.");
    returned.finish(health)?;
    println!("{RECOVERED}");
    Ok(())
}

/// One line with its end, whatever its bytes are. Empty only at the end of the
/// input, `None` if it cannot be read any more.
fn next_line(input: &mut impl std::io::BufRead) -> Option<String> {
    let mut line = vec![];
    input.read_until(b'\n', &mut line).ok()?;
    Some(String::from_utf8_lossy(&line).into_owned())
}

/// Only a line entered after the question counts, and only yes or no.
fn answer(lines: &std::sync::mpsc::Receiver<String>, question: &str) -> Result<bool, String> {
    while lines.try_recv().is_ok() {}
    loop {
        println!("{question}. Is that true? Type yes or no.");
        let line = lines
            .recv()
            .map_err(|_| "No answer. Access stays paused.")?;
        match line.trim().to_ascii_lowercase().as_str() {
            "yes" => return Ok(true),
            "no" => return Ok(false),
            _ => println!("That was not yes or no."),
        }
    }
}

// A repeated CLI key must not cause another complete HE-sector rewrite.
fn travel_targets(keys: &[u8]) -> Vec<Option<u8>> {
    if keys.is_empty() {
        return vec![None];
    }
    let mut seen = std::collections::BTreeSet::new();
    keys.iter()
        .copied()
        .filter(|k| seen.insert(*k))
        .map(Some)
        .collect()
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();
    glospace_protocol::set_report_logging(cli.trace_hid);
    match &cli.command {
        Commands::SetZoneLighting {
            target,
            color,
            brightness,
            core_brightness,
            confirm,
        } => {
            let operation = glospace_core::HardwareOperation::SetZoneLighting {
                target: match target.as_str() {
                    "side" => glospace_core::model::LightingTarget::Side,
                    "both" => glospace_core::model::LightingTarget::Both,
                    _ => glospace_core::model::LightingTarget::Keybed,
                },
                red: color.red,
                green: color.green,
                blue: color.blue,
                brightness_percent: cli::brightness_input(
                    *brightness,
                    *core_brightness || target == "side",
                )?
                .core_percent(),
            };
            operation.validate()?;
            println!("{}", operation.description());
            if *confirm {
                if glospace_core::shared_solid::permitted(std::slice::from_ref(&operation)).is_ok()
                    && !glospace_protocol::MANUAL_CONFIGURATION
                {
                    return Err(format!(
                        "{} To apply a Solid color, use a preset: glospace-cli preset apply",
                        glospace_protocol::OBSERVATION_ONLY
                    )
                    .into());
                }
                manual(cli.device_path.as_deref(), None, &[operation])?;
                println!("Lighting command sent.");
            } else {
                if !glospace_protocol::MANUAL_CONFIGURATION {
                    println!(
                        "Preview only; no HID access. {}",
                        glospace_protocol::OBSERVATION_ONLY
                    );
                    return Ok(());
                }
                println!("Preview only; no HID access. --confirm authorizes a write. Existing per-key overrides remain and may mask this effect.");
            }
            return Ok(());
        }
        Commands::Preset(presets) => {
            return presets.run(cli.device_path.as_deref()).map_err(Into::into)
        }
        Commands::SetPollingRate { rate, profile } => {
            // Reject unsafe requests before HID enumeration/opening, even when
            // another process holds the device or no keyboard is attached.
            glospace_protocol::validate_profile(*profile)?;
            glospace_protocol::validate_polling_rate(*rate)?;
        }
        Commands::FirmwareVerify { file, sha256 } => {
            let bytes = glospace_core::firmware::verify_firmware_artifact(file, sha256)?;
            println!("SHA-256 matches ({bytes} bytes). ZIP header present; archive contents, vendor authenticity and revision compatibility are NOT verified. Flashing is unavailable.");
            return Ok(());
        }
        Commands::FirmwareInspect {
            file,
            expected_sha256,
            target_product_id,
            target_pcb_revision,
            release_record,
            target_loaders,
        } => {
            use glospace_core::firmware::{
                inspect_firmware_for_target, inspect_with_release_record, InspectionTarget,
                MetadataVerdict,
            };
            let target = InspectionTarget {
                product_id: target_product_id.clone(),
                pcb_revision: target_pcb_revision.clone(),
            };
            let report = if let Some(record) = release_record {
                inspect_with_release_record(
                    file,
                    expected_sha256.as_deref(),
                    target,
                    record,
                    target_loaders.as_ref(),
                )?
            } else {
                inspect_firmware_for_target(file, expected_sha256.as_deref(), target)?
            };
            println!("{}", serde_json::to_string_pretty(&report)?);
            if report
                .admission
                .release_metadata
                .as_ref()
                .is_some_and(|v| v.outcome != MetadataVerdict::MatchedOfflineRecord)
            {
                return Err("Release record did not pass offline verification; see admission.release_metadata".into());
            }
            return Ok(());
        }
        Commands::FirmwareSimulate {
            transfer_fragments,
            engine,
        } => {
            let report = if *engine {
                serde_json::to_string_pretty(
                    &glospace_core::firmware::engine::simulate_stock_engine(),
                )?
            } else if *transfer_fragments {
                serde_json::to_string_pretty(
                    &glospace_core::firmware::simulation::transfer::simulate_transfer_scenarios(),
                )?
            } else {
                serde_json::to_string_pretty(
                    &glospace_core::firmware::simulation::simulate_firmware_scenarios(),
                )?
            };
            println!("{report}");
            return Ok(());
        }
        Commands::FirmwareDiscover | Commands::FirmwareDownload { .. } => {
            if !glospace_protocol::MANUAL_CONFIGURATION {
                return Err("Firmware archive research is unavailable in this alpha.".into());
            }
            let device = glospace_core::discover_devices()?
                .into_iter()
                .find(|device| {
                    cli.device_path
                        .as_ref()
                        .is_none_or(|path| *path == device.path)
                })
                .ok_or("No matching supported device connected")?;
            if let Commands::FirmwareDownload {
                kind,
                output,
                expected_sha256,
            } = &cli.command
            {
                let kind = if kind == "updater" {
                    glospace_core::firmware::ArtifactKind::Updater
                } else {
                    glospace_core::firmware::ArtifactKind::Firmware
                };
                let receipt = glospace_core::firmware::download_firmware_artifact(
                    &device,
                    kind,
                    output,
                    expected_sha256.as_deref(),
                )?;
                println!("{}", serde_json::to_string_pretty(&receipt)?);
            } else {
                println!(
                    "{}",
                    serde_json::to_string_pretty(
                        &glospace_core::firmware::discover_firmware_artifacts(&device)?
                    )?
                );
            }
            return Ok(());
        }
        Commands::ConfigPath => {
            println!("{}", glospace_core::model::default_config_path().display());
            return Ok(());
        }
        Commands::ConfigBackup { config, output } => {
            let source = config
                .clone()
                .unwrap_or_else(glospace_core::model::default_config_path);
            glospace_core::model::AppConfig::backup(&source, output)?;
            println!("Local configuration copied. Hardware contents were not read.");
            return Ok(());
        }
        Commands::TransactionStatus => {
            println!("{}", glospace_protocol::transaction_status()?);
            return Ok(());
        }
        Commands::Recover => return recover().map_err(Into::into),
        Commands::SharedSolidNotice { accept } => {
            use glospace_core::shared_solid::{accept_notice, NOTICE, NOTICE_TITLE};
            println!("{NOTICE_TITLE}");
            for line in NOTICE {
                println!("- {line}");
            }
            if *accept {
                accept_notice()?;
                println!("Accepted. This notice is not required again.");
            } else {
                println!("Run the same command with --accept to agree.");
            }
            return Ok(());
        }
        Commands::MonitorStatus => {
            println!(
                "{}",
                serde_json::to_string_pretty(&glospace_core::monitor::MonitorStatus::read()?)?
            );
            return Ok(());
        }
        Commands::ApplySaved {
            device_id,
            config,
            dry_run,
        } => {
            if !dry_run {
                return Err(glospace_core::backend::REPLAY_DISABLED.into());
            }
            let path = config
                .clone()
                .unwrap_or_else(glospace_core::model::default_config_path);
            let config = glospace_core::model::AppConfig::load(&path)?;
            let settings = config
                .device(device_id)
                .ok_or("No saved settings for this device ID")?;
            let operations = glospace_core::full_profile_operations(settings)?;
            for operation in &operations {
                operation.validate()?;
            }
            for operation in &operations {
                println!("{}", operation.description());
            }
            return Ok(());
        }
        Commands::CheckFirmware { json } => {
            let device = glospace_core::discover_devices()?
                .into_iter()
                .find(|device| {
                    cli.device_path
                        .as_ref()
                        .is_none_or(|path| *path == device.path)
                })
                .ok_or("No matching supported device connected")?;
            let versions = glospace_core::read_firmware_versions(Some(&device.path))?;
            let report = glospace_core::check_firmware_updates(&device, versions);
            if *json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                println!("{}: {}", report.status.label(), report.message);
                for component in report.components {
                    println!(
                        "{}: current {}, latest {}",
                        component.component,
                        component.current,
                        component.latest.as_deref().unwrap_or("unknown")
                    );
                }
            }
            return Ok(());
        }
        _ => {}
    }
    let path = cli.device_path.as_deref();
    match cli.command {
        Commands::SetActuation {
            actuation,
            profile,
            layer,
            deadzone,
            keys,
        } => {
            let targets = travel_targets(&keys);
            let ops = targets
                .into_iter()
                .map(|physical_key_id| Op::SetActuation {
                    profile,
                    layer,
                    actuation_mm: actuation,
                    deadzone_mm: deadzone,
                    physical_key_id,
                })
                .collect::<Vec<_>>();
            manual(path, Some((profile, layer)), &ops)?;
            println!(
                "Set actuation to {:.2}mm with {:.2}mm deadzone for {} (Profile {}, Layer {}).",
                actuation,
                deadzone,
                if keys.is_empty() {
                    "all keys".to_owned()
                } else {
                    format!("{} selected key(s)", ops.len())
                },
                profile,
                layer
            );
        }
        Commands::SetRapidTrigger {
            actuation,
            press,
            release,
            deadzone,
            profile,
            layer,
            keys,
        } => {
            let targets = travel_targets(&keys);
            let ops = targets
                .into_iter()
                .map(|physical_key_id| Op::SetRapidTrigger {
                    profile,
                    layer,
                    actuation_mm: actuation,
                    deadzone_mm: deadzone,
                    physical_key_id,
                    press_sensitivity_mm: press,
                    release_sensitivity_mm: release,
                })
                .collect::<Vec<_>>();
            manual(path, Some((profile, layer)), &ops)?;
            println!(
                "Rapid Trigger enabled for {}: Actuation={:.2}mm, Press={:.2}mm, Release={:.2}mm, Deadzone={:.2}mm",
                if keys.is_empty() {
                    "all keys".to_owned()
                } else {
                    format!("{} selected key(s)", ops.len())
                },
                actuation,
                press,
                release,
                deadzone
            );
        }
        Commands::SetPollingRate { rate, profile } => {
            manual(
                path,
                Some((profile, 0)),
                &[Op::SetPollingRate {
                    profile,
                    rate_hz: rate,
                }],
            )?;
            println!(
                "Sent polling-rate command for {} Hz (Profile {}).",
                rate, profile
            );
        }
        Commands::SetInputLatency { latency } => {
            manual(
                path,
                None,
                &[Op::SetInputLatency {
                    latency_ms: latency,
                }],
            )?;
            println!("Command set input latency to {}ms", latency);
        }
        Commands::SetLighting {
            color,
            brightness,
            core_brightness,
        } => {
            let brightness = cli::brightness_input(brightness, core_brightness)?;
            manual(
                path,
                None,
                &[Op::SetLighting {
                    red: color.red,
                    green: color.green,
                    blue: color.blue,
                    brightness_percent: brightness.core_percent(),
                }],
            )?;
            println!(
                "Set keybed and side LEDs to #{:02X}{:02X}{:02X} at {}.",
                color.red, color.green, color.blue, brightness
            );
        }
        Commands::SetPerKeyLighting { keys } => {
            let lighting = keys
                .iter()
                .map(|key| PerKeyLighting {
                    breathing: false,
                    physical_key_id: key.physical_key_id,
                    red: key.color.red,
                    green: key.color.green,
                    blue: key.color.blue,
                    brightness_percent: key.brightness,
                })
                .collect::<Vec<_>>();
            manual(path, None, &[Op::SetPerKeyLighting { keys: lighting }])?;
            println!("Applied static per-key lighting to {} key(s).", keys.len());
        }
        _ => return other(cli),
    }
    Ok(())
}

fn other(cli: Cli) -> Result<(), Box<dyn std::error::Error>> {
    let maintenance = match &cli.command {
        Commands::SetProfile { profile, layer } => Some(Op::SetProfile {
            profile: *profile,
            layer: *layer,
        }),
        Commands::Calibrate { stage } => Some(Op::Calibrate { stage: *stage }),
        Commands::CalibrateFull => Some(Op::CalibrateFull),
        Commands::Reset => Some(Op::Reset),
        Commands::Visualization { enable, seconds } => Some(Op::Visualization {
            enabled: *enable,
            seconds: *seconds,
        }),
        _ => None,
    };
    if let Some(operation) = maintenance {
        operation.validate()?;
        glospace_protocol::require_manual_configuration()?;
        let message = glospace_core::execute_operation(
            cli.device_path.as_deref(),
            &operation,
            |value, percent| {
                println!("Actuation: {:>3}% (firmware value {})", percent, value);
            },
        )?;
        println!("{message}");
        return Ok(());
    }
    let api = HidApi::new()?;

    if matches!(&cli.command, Commands::ListDevices) {
        let devices = GmmkDevice::supported_devices(&api)
            .into_iter()
            .map(|device| DeviceListEntry {
                id: device.instance_id,
                path: device.path,
                name: device.name,
                device_type: device.device_type,
                layout: device.layout,
                vendor_id: device.vendor_id,
                product_id: device.product_id,
            })
            .collect::<Vec<_>>();
        println!("{}", serde_json::to_string(&devices)?);
        return Ok(());
    }

    let device = match cli.device_path.as_deref() {
        Some(path) => GmmkDevice::open_path(&api, path)?,
        None => GmmkDevice::open(&api)?,
    };

    match cli.command {
        Commands::ListDevices
        | Commands::SetZoneLighting { .. }
        | Commands::Preset(_)
        | Commands::FirmwareDiscover
        | Commands::FirmwareDownload { .. }
        | Commands::FirmwareVerify { .. }
        | Commands::FirmwareInspect { .. }
        | Commands::FirmwareSimulate { .. }
        | Commands::ConfigPath
        | Commands::ConfigBackup { .. }
        | Commands::TransactionStatus
        | Commands::Recover
        | Commands::SharedSolidNotice { .. }
        | Commands::MonitorStatus
        | Commands::ApplySaved { .. }
        | Commands::CheckFirmware { .. } => unreachable!(),
        Commands::Info => {
            let versions = device.get_firmware_versions()?;
            println!("Keyboard firmware: KBv{:x}", versions.keyboard);
            println!("Radio firmware: RFv{:x}", versions.radio);
            println!("LED firmware: LEDv{:x}", versions.led);
        }

        Commands::GetProfile => {
            let response = device.get_profile()?;
            let (profile, layer) = GmmkDevice::parse_profile_response(&response)?;

            println!("Active profile: {}", profile);
            println!("Active layer: {}", layer);
        }

        _ => unreachable!("handled before opening the query endpoint"),
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn stray_bytes_do_not_end_the_input() {
        let mut input = &b"\xff\xfe\n\nyes\n"[..];
        let mut next = || super::next_line(&mut input).unwrap();
        assert!(next().ends_with('\n'));
        assert_eq!([next(), next(), next()], ["\n", "yes\n", ""]);
    }

    #[test]
    fn only_yes_or_no_after_the_question_is_an_answer() {
        for (before, after, expected) in [
            (vec!["yes"], vec!["no"], Ok(false)),
            (vec!["", "no", "y"], vec!["", "ok", "y", " YES "], Ok(true)),
            (vec!["yes"], vec![], Err(())),
        ] {
            let (typed, lines) = std::sync::mpsc::channel();
            for line in before {
                typed.send(line.to_owned()).unwrap();
            }
            let person = std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(300));
                for line in after {
                    typed.send(line.to_owned()).unwrap();
                }
            });
            let answer = super::answer(&lines, "Synthetic question");
            assert_eq!(answer.map_err(drop), expected);
            person.join().unwrap();
        }
    }

    #[test]
    fn travel_edits_keep_first_occurrence_without_repeating_sector_jobs() {
        assert_eq!(super::travel_targets(&[]), [None]);
        assert_eq!(
            super::travel_targets(&[30, 9, 30, 9, 255]),
            [Some(30), Some(9), Some(255)]
        );
    }
}
