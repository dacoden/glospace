// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
use super::HardwareOperation;
use crate::keymap;
use crate::model::{
    DeviceSettings, KeyPerformanceSettings, KeyTargetMode, LightingMode, ProfileSettings,
};
use glospace_protocol::PerKeyLighting;
use std::collections::BTreeMap;

fn actuation_operation(
    profile: usize,
    layer: usize,
    settings: &KeyPerformanceSettings,
    physical_key_id: Option<u8>,
) -> HardwareOperation {
    if settings.rapid_trigger.enabled {
        HardwareOperation::SetRapidTrigger {
            profile: profile as u8,
            layer: layer as u8,
            actuation_mm: settings.actuation_mm,
            press_sensitivity_mm: settings.rapid_trigger.press_sensitivity_mm,
            release_sensitivity_mm: settings.rapid_trigger.release_sensitivity_mm,
            deadzone_mm: settings.deadzone_mm,
            physical_key_id,
        }
    } else {
        HardwareOperation::SetActuation {
            profile: profile as u8,
            layer: layer as u8,
            actuation_mm: settings.actuation_mm,
            deadzone_mm: settings.deadzone_mm,
            physical_key_id,
        }
    }
}

fn actuation_operations(device: &DeviceSettings) -> Result<Vec<HardwareOperation>, String> {
    let profile_index = device.selected_profile;
    let layer_index = device.selected_layer;
    let profile = device.profile();
    let layer = device.layer();
    if layer.target_mode == KeyTargetMode::All {
        return Ok(vec![actuation_operation(
            profile_index,
            layer_index,
            &layer.global_settings(),
            None,
        )]);
    }

    let mut mapped = BTreeMap::new();
    for (logical_id, settings) in &layer.per_key {
        let physical_id = keymap::physical_key_id(profile.layout, logical_id)
            .filter(|_| logical_id != "Badge")
            .ok_or_else(|| format!("Unsupported travel key {logical_id}"))?;
        mapped.insert(physical_id, settings);
    }
    if mapped.is_empty() {
        return Err("Per-key actuation has no assigned keys for the selected layout.".to_owned());
    }
    Ok(mapped
        .into_iter()
        .map(|(physical_id, settings)| {
            actuation_operation(profile_index, layer_index, settings, Some(physical_id))
        })
        .collect())
}

pub fn lighting_operations(profile: &ProfileSettings) -> Result<Vec<HardwareOperation>, String> {
    lighting_state_operations(profile)
}

/// Standalone lighting, also used by the CLI. Does not touch calibration or selection.
pub fn lighting_state_operations(
    profile: &ProfileSettings,
) -> Result<Vec<HardwareOperation>, String> {
    if profile.layers.iter().any(|l| l.lighting.is_some()) {
        return Err("Layer lighting requires an explicit layer target".into());
    }
    legacy_lighting(profile)
}

fn legacy_lighting(profile: &ProfileSettings) -> Result<Vec<HardwareOperation>, String> {
    use crate::model::LightingTarget;
    if profile.lighting_effect.is_some() {
        return Err("Use Lighting Apply for this effect. Full profile cannot replay the previous solid or key table.".into());
    }
    let settings = &profile.lighting;
    if settings.mode == LightingMode::PerKey && settings.target != LightingTarget::Both {
        return Err("Per-key updates replace a shared override table; independent zone updates support solid effects only".into());
    }
    if settings.mode == LightingMode::All
        && (settings.target != LightingTarget::Both || settings.side_palette.is_some())
    {
        let zone =
            |target, choice: crate::model::LightingChoice| HardwareOperation::SetZoneLighting {
                target,
                red: choice.color[0],
                green: choice.color[1],
                blue: choice.color[2],
                brightness_percent: choice.brightness,
            };
        let mut operations = Vec::new();
        if settings.target != LightingTarget::Side {
            operations.push(zone(LightingTarget::Keybed, settings.palette));
        }
        if settings.target != LightingTarget::Keybed {
            operations.push(zone(
                LightingTarget::Side,
                settings.side_palette.unwrap_or(settings.palette),
            ));
        }
        for operation in &operations {
            operation.validate()?;
        }
        return Ok(operations);
    }
    let lighting = match profile.lighting.mode {
        LightingMode::All => {
            let choice = profile.lighting.palette;
            HardwareOperation::SetLighting {
                red: choice.color[0],
                green: choice.color[1],
                blue: choice.color[2],
                brightness_percent: choice.brightness,
            }
        }
        LightingMode::PerKey => {
            let mut mapped = BTreeMap::new();
            for (logical_id, choice) in &profile.lighting.per_key {
                let physical_id = keymap::physical_key_id(profile.layout, logical_id)
                    .filter(|_| logical_id != "Badge")
                    .ok_or_else(|| {
                        format!(
                            "Use Lighting Apply to resolve {logical_id} before table replacement"
                        )
                    })?;
                mapped.insert(physical_id, *choice);
            }
            if mapped.is_empty() {
                return Err(
                    "Per-key lighting has no assigned keys for the selected layout.".to_owned(),
                );
            }
            HardwareOperation::SetPerKeyLighting {
                keys: mapped
                    .into_iter()
                    .map(|(physical_key_id, choice)| PerKeyLighting {
                        breathing: false,
                        physical_key_id,
                        red: choice.color[0],
                        green: choice.color[1],
                        blue: choice.color[2],
                        brightness_percent: choice.brightness,
                    })
                    .collect(),
            }
        }
    };

    Ok(vec![lighting])
}

/// Legacy apply-saved sequence. Ordinary editors use selective preset plans.
/// Compatibility preview only. Never executable as a batch.
pub fn full_profile_operations(device: &DeviceSettings) -> Result<Vec<HardwareOperation>, String> {
    if device.selected_profile >= 3
        || device.selected_layer >= 3
        || device
            .profiles
            .get(device.selected_profile)
            .and_then(|p| p.layers.get(device.selected_layer))
            .is_none()
    {
        return Err("Invalid selected profile/layer or incomplete profile data".into());
    }
    let profile_index = device.selected_profile;
    let layer_index = device.selected_layer;
    let profile = device.profile();
    let layer = device.layer();

    if layer.omit_travel || layer.omit_latency {
        return Err(
            "Full profile cannot replay omitted Performance settings. Use selective Apply.".into(),
        );
    }
    let travel = actuation_operations(device)?;
    crate::planner::protect_bindings(&layer.bindings, profile.layout, &travel)?;

    let mut operations = vec![
        HardwareOperation::SetProfile {
            profile: profile_index as u8,
            layer: layer_index as u8,
        },
        HardwareOperation::SetPollingRate {
            profile: profile_index as u8,
            rate_hz: profile.polling_rate_hz,
        },
        HardwareOperation::SetInputLatency {
            latency_ms: layer.input_latency_ms,
        },
    ];
    operations.extend(travel);
    // Never replay the legacy profile fallback over newer layer data.
    if let Some(effect) = &layer.lighting {
        use crate::presets::{preset_operations, Preset, PresetKind, PresetLighting::*};
        match effect {
            Solid { .. } | Zones { .. } => {}
            PerKey { keys }
                if !keys.contains_key("Badge") && keys.values().all(|k| !k.breathing) => {}
            _ => return Err("Use Lighting Apply for this layer's effect".into()),
        }
        let lighting = Preset::workspace_draft(PresetKind::Lighting, profile, layer_index)?;
        operations.extend(preset_operations(
            &lighting,
            profile_index as u8,
            layer_index as u8,
        )?);
    } else {
        operations.extend(legacy_lighting(profile)?);
    }
    Ok(operations)
}
