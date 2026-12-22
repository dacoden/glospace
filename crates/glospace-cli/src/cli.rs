// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
use crate::color::{parse_rgb_color, PerKeyColorSpec, RgbColor};
use clap::{Parser, Subcommand};
use glospace_protocol::DEFAULT_ACTUATION_DEADZONE_MM;
use serde::Serialize;

#[derive(Parser)]
#[command(
    name = "glospace-cli",
    version,
    about = if glospace_protocol::MANUAL_CONFIGURATION {
        "GloSpace backend for Glorious peripherals"
    } else {
        glospace_protocol::OBSERVATION_ONLY
    }
)]
pub(crate) struct Cli {
    /// Print HID report diagnostics to stderr
    #[arg(long, global = true)]
    pub(crate) trace_hid: bool,
    /// Target a specific supported HID endpoint
    #[arg(long, global = true)]
    pub(crate) device_path: Option<String>,

    #[command(subcommand)]
    pub(crate) command: Commands,
}

#[derive(Serialize)]
pub(crate) struct DeviceListEntry {
    pub(crate) id: String,
    pub(crate) path: String,
    pub(crate) name: String,
    pub(crate) device_type: String,
    pub(crate) layout: String,
    pub(crate) vendor_id: u16,
    pub(crate) product_id: u16,
}

#[derive(Subcommand)]
pub(crate) enum Commands {
    /// Release a stop left by an unclear shared Solid. Asks you to unplug the keyboard.
    #[command(hide = !glospace_protocol::shared_solid_enabled())]
    Recover,
    /// Show the notice for the shared Solid color. It must be accepted once.
    #[command(hide = !glospace_protocol::shared_solid_enabled())]
    SharedSolidNotice {
        /// Confirm that you have read it
        #[arg(long)]
        accept: bool,
    },
    /// Preview solid reports without clearing overrides. Keybed can change all zones.
    SetZoneLighting {
        #[arg(long, value_parser = ["keybed", "side", "both"])]
        target: String,
        #[arg(long, value_parser = parse_rgb_color)]
        color: RgbColor,
        /// Base gain 0–100, rounded up. Side-only uses CORE units.
        #[arg(long, default_value_t = 100, value_parser = clap::value_parser!(u8).range(0..=100))]
        brightness: u8,
        /// Pass brightness in original CORE units (100% can be dimmer than 95%).
        #[arg(long)]
        core_brightness: bool,
        /// Explicitly authorize the zone write; hardware behavior remains unverified
        #[arg(long, hide = !glospace_protocol::MANUAL_CONFIGURATION)]
        confirm: bool,
    },
    /// Manage software presets and local mappings; application defaults to preview
    Preset(crate::presets::Presets),
    /// Discover official firmware artifacts for the connected model; never flash
    #[command(hide = !glospace_protocol::MANUAL_CONFIGURATION)]
    FirmwareDiscover,
    /// Download an official artifact without extracting, executing, or flashing it
    #[command(hide = !glospace_protocol::MANUAL_CONFIGURATION)]
    FirmwareDownload {
        /// firmware = model-specific archive; updater = Windows updater bundle
        #[arg(long, value_parser = ["firmware", "updater"], default_value = "firmware")]
        kind: String,
        /// New output path; existing files are never overwritten
        #[arg(long)]
        output: std::path::PathBuf,
        /// Optional independently obtained checksum; mismatch rejects the download
        #[arg(long)]
        expected_sha256: Option<String>,
    },
    /// Verify a downloaded archive's SHA-256 locally (not vendor authentication)
    FirmwareVerify {
        #[arg(long)]
        file: std::path::PathBuf,
        #[arg(long)]
        sha256: String,
    },
    /// Inspect a local package and report its evidence and admission blockers without hardware access
    FirmwareInspect {
        #[arg(long)]
        file: std::path::PathBuf,
        /// Optional independent SHA-256; a match does not authenticate the vendor
        #[arg(long)]
        expected_sha256: Option<String>,
        /// Optional expected CORE product identifier for an offline comparison
        #[arg(long)]
        target_product_id: Option<String>,
        /// Optional caller-reported PCB revision (unverified)
        #[arg(long)]
        target_pcb_revision: Option<String>,
        /// Verify one explicit signed release record using independently pinned policy
        #[arg(long)]
        release_record: Option<std::path::PathBuf>,
        /// Caller-reported exact KB,RF,LED loader revisions in component order
        #[arg(long, requires = "release_record", value_parser = parse_loaders, value_name = "KB,RF,LED")]
        target_loaders: Option<[String; 3]>,
    },
    /// Run synthetic update/recovery safety scenarios in memory; not a wire-protocol test
    FirmwareSimulate {
        /// Model recovered host transfer fragments with synthetic replies; no HID or vendor execution
        #[arg(long)]
        transfer_fragments: bool,
        /// Run the stock update policy against fixed, instrumented in-memory devices
        #[arg(long, conflicts_with = "transfer_fragments")]
        engine: bool,
    },
    /// Check official firmware metadata; never download or flash firmware
    CheckFirmware {
        #[arg(long)]
        json: bool,
    },
    /// Show the profile configuration path
    ConfigPath,
    /// Back up the validated local configuration without opening HID or overwriting files
    ConfigBackup {
        #[arg(long)]
        config: Option<std::path::PathBuf>,
        #[arg(long)]
        output: std::path::PathBuf,
    },
    /// Read recent observations from the independent background service
    MonitorStatus,
    /// Inspect local interruption state without opening HID
    TransactionStatus,
    /// Preview saved settings with --dry-run. Full profile replay is disabled.
    ApplySaved {
        #[arg(long)]
        device_id: String,
        #[arg(long)]
        config: Option<std::path::PathBuf>,
        /// Print the operation plan without opening hardware
        #[arg(long)]
        dry_run: bool,
    },
    /// List connected peripherals supported by this backend as JSON
    ListDevices,

    /// Read firmware information from the keyboard
    Info,

    /// Get the currently active profile/layer
    GetProfile,

    /// Set active profile and layer
    #[command(hide = !glospace_protocol::MANUAL_CONFIGURATION)]
    SetProfile {
        #[arg(short, long)]
        profile: u8,

        #[arg(short, long, default_value_t = 0)]
        layer: u8,
    },

    /// Set actuation for all or selected keys in millimeters (0.1-3.7)
    #[command(hide = !glospace_protocol::MANUAL_CONFIGURATION)]
    SetActuation {
        #[arg(short, long)]
        actuation: f32,

        #[arg(short = 'P', long, default_value_t = 0)]
        profile: u8,

        #[arg(short, long, default_value_t = 0)]
        layer: u8,

        #[arg(short, long, default_value_t = DEFAULT_ACTUATION_DEADZONE_MM)]
        deadzone: f32,

        /// Target physical key IDs; omit to update all keys
        #[arg(long = "key", value_parser = clap::value_parser!(u8).range(0..=167))]
        keys: Vec<u8>,
    },

    /// Configure Rapid Trigger for all or selected keys
    #[command(hide = !glospace_protocol::MANUAL_CONFIGURATION)]
    SetRapidTrigger {
        #[arg(short, long, default_value_t = 1.0)]
        actuation: f32,

        #[arg(short, long)]
        press: f32,

        #[arg(short, long)]
        release: f32,

        #[arg(short, long, default_value_t = DEFAULT_ACTUATION_DEADZONE_MM)]
        deadzone: f32,

        #[arg(short = 'P', long, default_value_t = 0)]
        profile: u8,

        #[arg(short, long, default_value_t = 0)]
        layer: u8,

        /// Target physical key IDs; omit to update all keys
        #[arg(long = "key", value_parser = clap::value_parser!(u8).range(0..=167))]
        keys: Vec<u8>,
    },

    /// Set polling rate (verified-safe values: 2000, 4000, 8000)
    #[command(hide = !glospace_protocol::MANUAL_CONFIGURATION)]
    SetPollingRate {
        #[arg(short, long)]
        rate: u32,

        #[arg(short = 'P', long, default_value_t = 0)]
        profile: u8,
    },

    /// Set input latency / debounce
    #[command(hide = !glospace_protocol::MANUAL_CONFIGURATION)]
    SetInputLatency {
        #[arg(short, long)]
        latency: u32,
    },

    /// Set a static color on the keybed and side LEDs, clearing ALL override modes
    #[command(hide = !glospace_protocol::MANUAL_CONFIGURATION)]
    SetLighting {
        /// RGB color as six hexadecimal digits, with or without '#'
        #[arg(short, long, value_parser = parse_rgb_color)]
        color: RgbColor,

        /// Keybed gain 0–100, rounded up. The side receives the same level.
        #[arg(short, long, default_value_t = 100, value_parser = clap::value_parser!(u8).range(0..=100))]
        brightness: u8,
        /// Pass brightness in original CORE units (100% can be dimmer than 95%).
        #[arg(long)]
        core_brightness: bool,
    },

    /// Set static colors on selected physical key IDs
    #[command(hide = !glospace_protocol::MANUAL_CONFIGURATION)]
    SetPerKeyLighting {
        /// Repeat for each key as ID:RRGGBB:BRIGHTNESS
        #[arg(long = "key", required = true, value_name = "ID:HEX:BRIGHTNESS")]
        keys: Vec<PerKeyColorSpec>,
    },

    /// Replace the stored sensor references, one step at a time. No undo is known
    ///
    /// 1 records rest positions and saves them. Keep all keys released. 3 starts
    /// recording full presses. 4 saves them. Typing is ignored from 3 until 4.
    #[command(hide = !glospace_protocol::MANUAL_CONFIGURATION)]
    Calibrate {
        #[arg(short, long)]
        stage: u8,
    },

    /// Record and save rest positions, replacing the stored ones. Keep all keys released
    #[command(hide = !glospace_protocol::MANUAL_CONFIGURATION)]
    CalibrateFull,

    /// Show how far a moving key is pressed for a few seconds, then switch off
    ///
    /// Reports a processed position from 0 to 40, not a distance in mm. Let it
    /// finish. An interrupted command cannot switch the keyboard's mode off.
    #[command(hide = !glospace_protocol::MANUAL_CONFIGURATION)]
    Visualization {
        #[arg(long)]
        enable: bool,

        /// Number of seconds to stream before automatically disabling (1-60)
        #[arg(long, default_value_t = 5, value_parser = clap::value_parser!(u64).range(1..=60))]
        seconds: u64,
    },

    /// Send the CORE reset command
    #[command(hide = !glospace_protocol::MANUAL_CONFIGURATION)]
    Reset,
}

fn parse_loaders(text: &str) -> Result<[String; 3], String> {
    let parts: Vec<_> = text.split(',').map(str::to_owned).collect();
    if parts.iter().any(String::is_empty) {
        return Err("Missing loader revision".into());
    }
    parts
        .try_into()
        .map_err(|_| "Expected three comma-separated KB,RF,LED loader revisions".into())
}

pub(crate) fn brightness_input(
    request: u8,
    core: bool,
) -> Result<glospace_protocol::BaseBrightness, String> {
    use glospace_protocol::BaseBrightness;
    let value = if core {
        BaseBrightness::from_core(request)
    } else {
        BaseBrightness::from_gain(request)
    };
    value.map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_schema_and_new_read_only_commands_parse() {
        use clap::CommandFactory;
        Cli::command().debug_assert();
        for args in [
            vec!["glospace-cli", "check-firmware", "--json"],
            vec!["glospace-cli", "monitor-status"],
            vec!["glospace-cli", "config-path"],
            vec![
                "glospace-cli",
                "apply-saved",
                "--device-id",
                "test",
                "--dry-run",
            ],
        ] {
            assert!(Cli::try_parse_from(args).is_ok());
        }
    }

    #[test]
    fn invalid_key_in_a_multi_key_command_fails_before_hardware_access() {
        assert!(Cli::try_parse_from([
            "glospace-cli",
            "set-actuation",
            "--actuation",
            "1",
            "--key",
            "9",
            "--key",
            "168"
        ])
        .is_err());
    }
}
