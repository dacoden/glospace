// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
use crate::{
    calculate_checksum, profile_layer_to_fw_value, GmmkDevice, GmmkError,
    DEFAULT_ACTUATION_DEADZONE_MM,
};

#[derive(Debug, Clone)]
pub struct RapidTriggerConfig {
    pub press_sensitivity_mm: f32,
    pub release_sensitivity_mm: f32,
}

#[derive(Debug, Clone)]
pub struct ActuationConfig {
    pub profile_index: u8,
    pub layer_index: u8,
    pub actuation_mm: f32,
    pub rapid_trigger: Option<RapidTriggerConfig>,
    pub deadzone_mm: Option<f32>,
    pub physical_key_id: Option<u8>,
}

pub fn mm_to_actuation_fw(mm: f32) -> Result<u8, GmmkError> {
    if !(0.1..=3.7).contains(&mm) {
        return Err(GmmkError::InvalidActuation(mm));
    }

    // CORE:
    // round(value * 10) - 1
    // clamp to [1, 40]
    let raw = (mm * 10.0).round() as i32 - 1;
    Ok(raw.clamp(1, 36) as u8)
}

pub fn mm_to_rapid_trigger_fw(mm: f32) -> Result<u8, GmmkError> {
    if !(0.1..=1.0).contains(&mm) {
        return Err(GmmkError::InvalidRapidTrigger(mm));
    }

    // CORE uses the same firmware conversion as ActuationToRapidTrigger().
    let raw = (mm * 10.0).round() as i32 - 1;
    Ok(raw.clamp(1, 9) as u8)
}

pub fn mm_to_deadzone_fw(mm: f32) -> Result<u8, GmmkError> {
    if !(0.1..=3.7).contains(&mm) {
        return Err(GmmkError::InvalidDeadzone(mm));
    }

    // CORE:
    // round(value * 10) - 1
    // clamp to [1, 36]
    let raw = (mm * 10.0).round() as i32 - 1;
    Ok(raw.clamp(1, 36) as u8)
}

pub(crate) fn prepare_actuation_payload(config: &ActuationConfig) -> Result<[u8; 64], GmmkError> {
    if let Some(key) = config.physical_key_id.filter(|key| *key >= 168) {
        return Err(GmmkError::InvalidActuationKey(key));
    }
    let profile_layer = profile_layer_to_fw_value(config.profile_index, config.layer_index)?;

    let mut payload = [0u8; 64];

    payload[0] = 26; // 0x1A
    payload[1] = profile_layer;
    payload[2] = 0;
    payload[3] = if config.rapid_trigger.is_some() {
        128
    } else {
        0
    };

    let travel = mm_to_actuation_fw(config.actuation_mm)?;
    payload[4] = travel;

    match config.physical_key_id {
        Some(key_id) => {
            payload[5] = 0;
            payload[6] = key_id;
        }
        None => {
            payload[5] = 1;
            payload[6] = 0;
        }
    }

    payload[7] = calculate_checksum(&payload[0..7]);

    // CORE writes the actuation value a second time at byte 8.
    payload[8] = travel;

    if let Some(rt) = &config.rapid_trigger {
        payload[9] = mm_to_rapid_trigger_fw(rt.press_sensitivity_mm)?;
        payload[10] = mm_to_rapid_trigger_fw(rt.release_sensitivity_mm)?;
    }

    payload[25] = match config.deadzone_mm {
        Some(deadzone) => mm_to_deadzone_fw(deadzone)?,
        // CORE's global state always carries a deadzone and defaults it to
        // 3.7 mm. Per-key writes omit it, which CORE encodes as 40.
        None if config.physical_key_id.is_none() => {
            mm_to_deadzone_fw(DEFAULT_ACTUATION_DEADZONE_MM)?
        }
        None => 40,
    };

    Ok(payload)
}

impl GmmkDevice {
    fn enable_custom_actuation_mode(&self) -> Result<(), GmmkError> {
        let mut payload = [0u8; 64];

        payload[0] = 29; // 0x1D
        payload[1] = 3; // Custom Hall Effect Mode

        payload[7] = calculate_checksum(&payload[0..7]);

        self.send_feature(&payload)
    }

    pub fn set_actuation(&self, config: &ActuationConfig) -> Result<(), GmmkError> {
        // Validate and build both reports before changing device state.
        let payload = prepare_actuation_payload(config)?;

        // CORE always switches to custom HE mode immediately before updating
        // global/per-key actuation and Rapid Trigger settings.
        self.journal
            .check_actuation(config.profile_index, config.layer_index)?;
        self.enable_custom_actuation_mode()?;
        self.send_feature(&payload)
    }
}
