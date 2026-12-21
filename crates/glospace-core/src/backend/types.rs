// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
use crate::firmware::FirmwareUpdateReport;
use glospace_protocol::{PerKeyLighting, SupportedDevice};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceDescriptor {
    pub id: String,
    pub path: String,
    pub name: String,
    pub device_type: String,
    pub layout: String,
    pub vendor_id: u16,
    pub product_id: u16,
}

impl From<SupportedDevice> for DeviceDescriptor {
    fn from(device: SupportedDevice) -> Self {
        Self {
            id: device.instance_id,
            path: device.path,
            name: device.name,
            device_type: device.device_type,
            layout: device.layout,
            vendor_id: device.vendor_id,
            product_id: device.product_id,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceSnapshot {
    pub active_profile: usize,
    pub active_layer: usize,
    pub firmware: String,
    pub firmware_update: FirmwareUpdateReport,
}

#[derive(Debug, Clone, PartialEq)]
pub enum HardwareOperation {
    SetLinkedBreathing(glospace_protocol::BreathingPreview),
    SetBuiltinLighting(glospace_protocol::BuiltinPreview),
    SetPatternLighting(glospace_protocol::PatternPreview),
    SetWaveLighting(glospace_protocol::WavePreview),
    SetReactiveLighting(glospace_protocol::ReactivePreview),
    SetZoneLighting {
        target: crate::model::LightingTarget,
        red: u8,
        green: u8,
        blue: u8,
        brightness_percent: u8,
    },
    SetProfile {
        profile: u8,
        layer: u8,
    },
    SetActuation {
        profile: u8,
        layer: u8,
        actuation_mm: f32,
        deadzone_mm: f32,
        physical_key_id: Option<u8>,
    },
    SetRapidTrigger {
        profile: u8,
        layer: u8,
        actuation_mm: f32,
        press_sensitivity_mm: f32,
        release_sensitivity_mm: f32,
        deadzone_mm: f32,
        physical_key_id: Option<u8>,
    },
    SetPollingRate {
        profile: u8,
        rate_hz: u32,
    },
    SetInputLatency {
        latency_ms: u32,
    },
    SetLighting {
        red: u8,
        green: u8,
        blue: u8,
        brightness_percent: u8,
    },
    SetPerKeyLighting {
        keys: Vec<PerKeyLighting>,
    },
    Calibrate {
        stage: u8,
    },
    CalibrateFull,
    Visualization {
        enabled: bool,
        seconds: u64,
    },
    Reset,
}

impl HardwareOperation {
    /// Validate the whole batch before the first device write.
    pub fn validate(&self) -> Result<(), String> {
        use glospace_protocol::*;
        // The protocol container also fits LEDs and unused matrix holes.
        // They are not verified HE switches on this board.
        if let Self::SetActuation {
            physical_key_id: Some(slot),
            ..
        }
        | Self::SetRapidTrigger {
            physical_key_id: Some(slot),
            ..
        } = self
        {
            if !crate::keymap::keybed(crate::model::KeyboardLayout::Iso).any(|(_, id)| id == *slot)
            {
                return Err(format!("Unsupported physical HE key {slot}"));
            }
        }
        let result = match self {
            Self::SetBuiltinLighting(effect) => return effect.validate_apply(),
            Self::SetPatternLighting(effect) => return effect.validate_apply(),
            Self::SetWaveLighting(effect) => return effect.validate_apply(),
            Self::SetReactiveLighting(effect) => return effect.validate_apply(),
            // BreathingPreview can only be constructed with validated protocol fields.
            Self::SetLinkedBreathing(_) => Ok(()),
            Self::SetProfile { profile, layer } => {
                profile_layer_to_fw_value(*profile, *layer).map(|_| ())
            }
            Self::SetActuation {
                profile,
                layer,
                actuation_mm,
                deadzone_mm,
                physical_key_id,
            } => validate_actuation(&ActuationConfig {
                profile_index: *profile,
                layer_index: *layer,
                actuation_mm: *actuation_mm,
                deadzone_mm: Some(*deadzone_mm),
                physical_key_id: *physical_key_id,
                rapid_trigger: None,
            }),
            Self::SetRapidTrigger {
                profile,
                layer,
                actuation_mm,
                deadzone_mm,
                physical_key_id,
                press_sensitivity_mm,
                release_sensitivity_mm,
            } => validate_actuation(&ActuationConfig {
                profile_index: *profile,
                layer_index: *layer,
                actuation_mm: *actuation_mm,
                deadzone_mm: Some(*deadzone_mm),
                physical_key_id: *physical_key_id,
                rapid_trigger: Some(RapidTriggerConfig {
                    press_sensitivity_mm: *press_sensitivity_mm,
                    release_sensitivity_mm: *release_sensitivity_mm,
                }),
            }),
            Self::SetPollingRate { profile, rate_hz } => {
                validate_profile(*profile).and_then(|_| validate_polling_rate(*rate_hz))
            }
            Self::SetInputLatency { latency_ms } if !matches!(latency_ms, 0 | 2 | 8 | 16) => {
                Err(GmmkError::InvalidInputLatency(*latency_ms))
            }
            Self::SetLighting {
                brightness_percent, ..
            }
            | Self::SetZoneLighting {
                brightness_percent, ..
            } if *brightness_percent > 100 => {
                Err(GmmkError::InvalidLightingBrightness(*brightness_percent))
            }
            Self::SetPerKeyLighting { keys } => {
                // A table containing only an unused host slot would still
                // replace every real override. Accept exact-model LEDs only.
                let mut seen = [false; PER_KEY_LIGHTING_SLOT_COUNT];
                for key in keys {
                    let slot = key.physical_key_id;
                    if slot != crate::keymap::ISO_BADGE_LED
                        && !crate::keymap::keybed(crate::model::KeyboardLayout::Iso)
                            .any(|(_, id)| id == slot)
                    {
                        return Err(format!("Unsupported physical lighting slot {slot}"));
                    }
                    if std::mem::replace(&mut seen[usize::from(slot)], true) {
                        return Err(format!("Duplicate physical lighting slot {slot}"));
                    }
                }
                validate_lighting_keys(keys)
            }
            Self::Calibrate { stage } if !(1..=4).contains(stage) => {
                Err(GmmkError::InvalidCalibrationStage(*stage))
            }
            _ => Ok(()),
        };
        result.map_err(|error| format!("{}: {error}", self.name()))
    }

    pub const fn name(&self) -> &'static str {
        match self {
            Self::SetLinkedBreathing(_) => "set-linked-breathing",
            Self::SetBuiltinLighting(_) => "set-builtin-lighting",
            Self::SetPatternLighting(_) => "set-pattern-lighting",
            Self::SetWaveLighting(_) => "set-wave-lighting",
            Self::SetReactiveLighting(_) => "set-reactive-lighting",
            Self::SetZoneLighting { .. } => "set-zone-lighting",
            Self::SetProfile { .. } => "set-profile",
            Self::SetActuation { .. } => "set-actuation",
            Self::SetRapidTrigger { .. } => "set-rapid-trigger",
            Self::SetPollingRate { .. } => "set-polling-rate",
            Self::SetInputLatency { .. } => "set-input-latency",
            Self::SetLighting { .. } => "set-lighting",
            Self::SetPerKeyLighting { .. } => "set-per-key-lighting",
            Self::Calibrate { .. } => "calibrate",
            Self::CalibrateFull => "calibrate-full",
            Self::Visualization { .. } => "visualization",
            Self::Reset => "reset",
        }
    }

    /// Keep stored CORE units explicit in dry-run descriptions.
    fn base_level(raw: u8, side_only: bool) -> String {
        match crate::model::BaseBrightness::from_core(raw) {
            Ok(level) if side_only => format!("CORE side level {}/20", level.level()),
            Ok(level) => level.to_string(),
            Err(err) => err.to_string(),
        }
    }

    /// A concise, shell-like representation useful for dry-run diagnostics.
    pub fn description(&self) -> String {
        match self {
            Self::SetLinkedBreathing(effect) => effect.to_string(),
            Self::SetBuiltinLighting(effect) => effect.to_string(),
            Self::SetPatternLighting(effect) => effect.to_string(),
            Self::SetWaveLighting(effect) => effect.to_string(),
            Self::SetReactiveLighting(effect) => effect.to_string(),
            Self::SetZoneLighting { target, red, green, blue, brightness_percent } => {
                let zone = match target {
                    crate::model::LightingTarget::Keybed => "keybed",
                    crate::model::LightingTarget::Side => "side",
                    crate::model::LightingTarget::Both => "both",
                };
                let level = Self::base_level(*brightness_percent, *target == crate::model::LightingTarget::Side);
                format!("set-zone-lighting --target {zone} --color {red:02X}{green:02X}{blue:02X} --brightness {brightness_percent} --core-brightness  # {level}")
            }
            Self::SetProfile { profile, layer } => {
                format!("set-profile --profile {profile} --layer {layer}")
            }
            Self::SetActuation {
                profile,
                layer,
                actuation_mm,
                deadzone_mm,
                physical_key_id,
            } => format!(
                "set-actuation --actuation {actuation_mm:.1} --deadzone {deadzone_mm:.1} --profile {profile} --layer {layer}{}",
                physical_key_id
                    .map(|key| format!(" --key {key}"))
                    .unwrap_or_default()
            ),
            Self::SetRapidTrigger {
                profile,
                layer,
                actuation_mm,
                press_sensitivity_mm,
                release_sensitivity_mm,
                deadzone_mm,
                physical_key_id,
            } => format!(
                "set-rapid-trigger --actuation {actuation_mm:.1} --press {press_sensitivity_mm:.1} --release {release_sensitivity_mm:.1} --deadzone {deadzone_mm:.1} --profile {profile} --layer {layer}{}",
                physical_key_id
                    .map(|key| format!(" --key {key}"))
                    .unwrap_or_default()
            ),
            Self::SetPollingRate { profile, rate_hz } => {
                format!("set-polling-rate --rate {rate_hz} --profile {profile}")
            }
            Self::SetInputLatency { latency_ms } => {
                format!("set-input-latency --latency {latency_ms}")
            }
            Self::SetLighting {
                red,
                green,
                blue,
                brightness_percent,
            } => format!(
                "set-lighting --color {red:02X}{green:02X}{blue:02X} --brightness {brightness_percent} --core-brightness  # {} · clears override modes", Self::base_level(*brightness_percent, false)
            ),
            Self::SetPerKeyLighting { keys } if keys.iter().any(|k| k.breathing) => {
                // Raw CLI set-per-key-lighting is steady only. Never print a lossy replay command.
                let slots = keys.iter().map(|k| {
                    let mode = if k.breathing { "Breathing peak" } else { "steady" };
                    format!(
                        "{} #{:02X}{:02X}{:02X} {}% {mode}",
                        k.physical_key_id, k.red, k.green, k.blue, k.brightness_percent
                    )
                }).collect::<Vec<_>>();
                format!("Replace override table via preset · {}", slots.join(", "))
            }
            Self::SetPerKeyLighting { keys } => {
                let keys = keys
                    .iter()
                    .map(|key| {
                        format!(
                            " --key {}:{:02X}{:02X}{:02X}:{}",
                            key.physical_key_id,
                            key.red,
                            key.green,
                            key.blue,
                            key.brightness_percent
                        )
                    })
                    .collect::<String>();
                format!("set-per-key-lighting{keys}")
            }
            Self::Calibrate { stage } => format!("calibrate --stage {stage}"),
            Self::CalibrateFull => "calibrate-full".to_owned(),
            Self::Visualization { enabled, seconds } => {
                format!("visualization --enable {enabled} --seconds {seconds}")
            }
            Self::Reset => "reset".to_owned(),
        }
    }
}
