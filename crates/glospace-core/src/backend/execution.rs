// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
use super::discovery::open_device;
use super::HardwareOperation;
use glospace_protocol::{ActuationConfig, GmmkDevice, RapidTriggerConfig};
use hidapi::HidApi;
use std::time::Duration;

fn execute_on_device<F>(
    device: &GmmkDevice,
    operation: &HardwareOperation,
    on_visualization_sample: &mut F,
) -> Result<String, String>
where
    F: FnMut(u8, u8),
{
    match operation {
        HardwareOperation::SetBuiltinLighting(effect) => {
            effect.send(device).map_err(|error| error.to_string())?;
            Ok(format!("{} keybed report sent.", effect.label()))
        }
        HardwareOperation::SetPatternLighting(effect) => {
            effect.send(device).map_err(|error| error.to_string())?;
            Ok(format!("{} keybed report sent.", effect.effect().label()))
        }
        HardwareOperation::SetWaveLighting(effect) => {
            effect.send(device).map_err(|error| error.to_string())?;
            Ok(format!("{} keybed report sent.", effect.wave().label()))
        }
        HardwareOperation::SetReactiveLighting(effect) => {
            effect.send(device).map_err(|error| error.to_string())?;
            Ok(format!("{} keybed report sent.", effect.effect().label()))
        }
        HardwareOperation::SetLinkedBreathing(effect) => {
            effect.send(device).map_err(|error| error.to_string())?;
            Ok("Linked Breathing report sent.".into())
        }
        HardwareOperation::SetZoneLighting {
            target,
            red,
            green,
            blue,
            brightness_percent,
        } => {
            match target {
                crate::model::LightingTarget::Keybed => {
                    device.set_keybed_lighting(*red, *green, *blue, *brightness_percent)
                }
                crate::model::LightingTarget::Side => {
                    device.set_side_lighting(*red, *green, *blue, *brightness_percent)
                }
                crate::model::LightingTarget::Both => device
                    .set_keybed_lighting(*red, *green, *blue, *brightness_percent)
                    .and_then(|()| {
                        device.set_side_lighting(*red, *green, *blue, *brightness_percent)
                    }),
            }
            .map_err(|e| e.to_string())?;
            Ok(format!(
                "{} lighting command sent; effective appearance not read back",
                target.label()
            ))
        }
        HardwareOperation::SetProfile { profile, layer } => {
            device
                .set_profile(*profile, *layer)
                .map_err(|error| error.to_string())?;
            Ok(format!(
                "Profile command sent: profile {profile}, layer {layer}."
            ))
        }
        HardwareOperation::SetActuation {
            profile,
            layer,
            actuation_mm,
            deadzone_mm,
            physical_key_id,
        } => {
            device
                .set_actuation(&ActuationConfig {
                    profile_index: *profile,
                    layer_index: *layer,
                    actuation_mm: *actuation_mm,
                    rapid_trigger: None,
                    deadzone_mm: Some(*deadzone_mm),
                    physical_key_id: *physical_key_id,
                })
                .map_err(|error| error.to_string())?;
            Ok(format!(
                "Set actuation to {actuation_mm:.2}mm with {deadzone_mm:.2}mm deadzone for {} (Profile {profile}, Layer {layer}).",
                physical_key_id
                    .map(|key| format!("physical key {key}"))
                    .unwrap_or_else(|| "all keys".to_owned())
            ))
        }
        HardwareOperation::SetRapidTrigger {
            profile,
            layer,
            actuation_mm,
            press_sensitivity_mm,
            release_sensitivity_mm,
            deadzone_mm,
            physical_key_id,
        } => {
            device
                .set_actuation(&ActuationConfig {
                    profile_index: *profile,
                    layer_index: *layer,
                    actuation_mm: *actuation_mm,
                    rapid_trigger: Some(RapidTriggerConfig {
                        press_sensitivity_mm: *press_sensitivity_mm,
                        release_sensitivity_mm: *release_sensitivity_mm,
                    }),
                    deadzone_mm: Some(*deadzone_mm),
                    physical_key_id: *physical_key_id,
                })
                .map_err(|error| error.to_string())?;
            Ok(format!(
                "Rapid Trigger enabled for {}: Actuation={actuation_mm:.2}mm, Press={press_sensitivity_mm:.2}mm, Release={release_sensitivity_mm:.2}mm, Deadzone={deadzone_mm:.2}mm",
                physical_key_id
                    .map(|key| format!("physical key {key}"))
                    .unwrap_or_else(|| "all keys".to_owned())
            ))
        }
        HardwareOperation::SetPollingRate { profile, rate_hz } => {
            device
                .set_polling_rate(*profile, *rate_hz)
                .map_err(|error| error.to_string())?;
            Ok(format!(
                "Sent polling-rate command for {rate_hz} Hz (Profile {profile})."
            ))
        }
        HardwareOperation::SetInputLatency { latency_ms } => {
            device
                .set_input_latency(*latency_ms)
                .map_err(|error| error.to_string())?;
            Ok(format!("Command set input latency to {latency_ms}ms"))
        }
        HardwareOperation::SetLighting {
            red,
            green,
            blue,
            brightness_percent,
        } => {
            device
                .set_solid_lighting(*red, *green, *blue, *brightness_percent)
                .map_err(|error| error.to_string())?;
            Ok(format!(
                "Set keybed and side LEDs to #{red:02X}{green:02X}{blue:02X} at {brightness_percent}% brightness."
            ))
        }
        HardwareOperation::SetPerKeyLighting { keys } => {
            device
                .set_per_key_lighting(keys)
                .map_err(|error| error.to_string())?;
            Ok(format!(
                "Sent the override table with {} selected slots.",
                keys.len()
            ))
        }
        HardwareOperation::Calibrate { stage } => {
            device
                .calibrate(*stage)
                .map_err(|error| error.to_string())?;
            if *stage == 1 {
                Ok("Calibration startup sequence (stages 1 and 2) sent.".to_owned())
            } else {
                Ok(format!("Calibration stage {stage} command sent."))
            }
        }
        HardwareOperation::CalibrateFull => {
            device.calibrate_full().map_err(|error| error.to_string())?;
            Ok("Calibration startup sequence (stages 1 and 2) sent.".to_owned())
        }
        HardwareOperation::Visualization { enabled, seconds } => {
            if *enabled {
                device
                    .visualize_for(Duration::from_secs(*seconds), on_visualization_sample)
                    .map_err(|error| error.to_string())?;
                Ok("Actuation visualization disabled.".to_owned())
            } else {
                device
                    .disable_visualization()
                    .map_err(|error| error.to_string())?;
                Ok("Actuation visualization disabled.".to_owned())
            }
        }
        HardwareOperation::Reset => {
            device.reset().map_err(|error| error.to_string())?;
            Ok("Reset command sent.".to_owned())
        }
    }
}

// A context-free executor must never be an alternative to the saved
// binding checks or to the full-profile preflight.
fn standalone(operations: &[HardwareOperation]) -> Result<(), String> {
    use HardwareOperation::*;
    for op in operations {
        op.validate()?;
    }
    match operations {
        [SetActuation { .. } | SetRapidTrigger { .. } | SetPollingRate { .. }] => {
            Err("Addressed settings require the guarded target planner".into())
        }
        [_] => Ok(()),
        _ => Err("Use a guarded plan for a batch of operations".into()),
    }
}

pub fn execute_operation<F>(
    path: Option<&str>,
    operation: &HardwareOperation,
    mut on_visualization_sample: F,
) -> Result<String, String>
where
    F: FnMut(u8, u8),
{
    standalone(std::slice::from_ref(operation))?;
    glospace_protocol::require_manual_configuration()?;
    let api = HidApi::new().map_err(|error| format!("Unable to initialize HID: {error}"))?;
    let device = open_device(&api, path)?;
    standalone_on_device(device, operation, &mut on_visualization_sample)
}

pub fn execute_sequence<F>(
    path: Option<&str>,
    operations: &[HardwareOperation],
    mut on_visualization_sample: F,
) -> Result<String, String>
where
    F: FnMut(u8, u8),
{
    if operations.is_empty() {
        return Ok("No hardware operations requested.".into());
    }
    standalone(operations)?;
    glospace_protocol::require_manual_configuration()?;
    let api = HidApi::new().map_err(|error| format!("Unable to initialize HID: {error}"))?;
    let device = open_device(&api, path)?;
    standalone_on_device(device, &operations[0], &mut on_visualization_sample)
}

/// Internal dispatch after the caller has checked ownership and scope.
pub(crate) fn execute_sequence_on_device<F>(
    device: &GmmkDevice,
    operations: &[HardwareOperation],
    mut on_visualization_sample: F,
) -> Result<String, String>
where
    F: FnMut(u8, u8),
{
    for operation in operations {
        operation.validate()?;
    }
    let mut messages = Vec::new();
    for operation in operations {
        let message = execute_on_device(device, operation, &mut on_visualization_sample)
            .map_err(|error| format!("{}: {error}", operation.description()))?;
        if !message.is_empty() {
            messages.push(message);
        }
    }
    if messages.is_empty() {
        Ok("Commands completed successfully.".to_owned())
    } else {
        Ok(messages.join(" · "))
    }
}

/// GUI operations carry the selected identity as well as a potentially reused path.
pub fn execute_selected(
    descriptor: &super::DeviceDescriptor,
    operations: &[HardwareOperation],
) -> Result<String, String> {
    standalone(operations)?;
    glospace_protocol::require_manual_configuration()?;
    let device = super::discovery::open_selected(descriptor)?;
    standalone_on_device(device, &operations[0], &mut |_, _| {})
}

fn standalone_on_device<F: FnMut(u8, u8)>(
    device: GmmkDevice,
    op: &HardwareOperation,
    callback: &mut F,
) -> Result<String, String> {
    use glospace_protocol::Target;
    let target = match op {
        HardwareOperation::Calibrate { .. } | HardwareOperation::CalibrateFull => {
            Target::Calibration
        }
        HardwareOperation::Reset => Target::Reset,
        HardwareOperation::Visualization { .. } => Target::Visualization,
        HardwareOperation::SetProfile { profile, layer } => Target::Switch(*profile, *layer),
        _ => {
            let response = device.get_profile().map_err(|e| e.to_string())?;
            let (p, l) = crate::presets::active_tuple_for_apply(&response)?;
            Target::Pair(p, l)
        }
    };
    if let (Some(color), Target::Pair(p, l)) = (
        crate::planner::shared_solid(std::slice::from_ref(op))?,
        target,
    ) {
        crate::shared_solid::submit(device, (p, l), color, &mut |_| {})?;
        return Ok(crate::shared_solid::COMPLETED.into());
    }
    device.submit(target, || {
        let message = execute_on_device(&device, op, callback)?;
        if let Target::Switch(p, l) = target {
            let response = device.get_profile().map_err(|e| e.to_string())?;
            if crate::presets::active_tuple_for_apply(&response)? != (p, l) {
                return Err("Profile sent, active target unconfirmed. Stop without retry.".into());
            }
        }
        Ok(message)
    })
}

/// Legacy configuration previews have no authority to execute.
pub const REPLAY_DISABLED: &str = "Full profile replay is disabled to keep calibration separate. Use Lighting or Performance Apply, or preview with apply-saved --dry-run.";

pub fn execute_full_profile(
    _config: &crate::model::AppConfig,
    _descriptor: &super::DeviceDescriptor,
    _operations: &[HardwareOperation],
) -> Result<String, String> {
    Err(REPLAY_DISABLED.into())
}
