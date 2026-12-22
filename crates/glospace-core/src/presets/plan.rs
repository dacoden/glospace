// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
use super::{
    BuiltinPreview, PaletteEffect, Performance, PerformanceScope, Preset, PresetKind,
    PresetLighting,
};
use crate::{
    keymap::{physical_key_id, ISO_BADGE_LED},
    model::KeyboardLayout,
    DeviceDescriptor, HardwareOperation,
};
use glospace_protocol::GmmkDevice;
use std::collections::{BTreeMap, BTreeSet};

fn key(
    kind: PresetKind,
    layout: KeyboardLayout,
    name: &str,
    seen: &mut BTreeSet<u8>,
) -> Result<u8, String> {
    let id = match (kind, layout, name) {
        (PresetKind::Lighting, KeyboardLayout::Iso, "Badge") => ISO_BADGE_LED,
        (PresetKind::Performance, _, "Badge") => {
            return Err("Badge is an LED zone, not an actuation key".into())
        }
        _ => physical_key_id(layout, name)
            .ok_or_else(|| format!("Unknown {} logical key: {name}", layout.label()))?,
    };
    if !seen.insert(id) {
        return Err(format!("Duplicate physical key: {name}"));
    }
    Ok(id)
}

fn performance(
    settings: &Performance,
    profile: u8,
    layer: u8,
    key: Option<u8>,
) -> HardwareOperation {
    match &settings.rapid_trigger {
        Some(rt) => HardwareOperation::SetRapidTrigger {
            profile,
            layer,
            actuation_mm: settings.actuation_mm,
            deadzone_mm: settings.deadzone_mm,
            physical_key_id: key,
            press_sensitivity_mm: rt.press_mm,
            release_sensitivity_mm: rt.release_mm,
        },
        None => HardwareOperation::SetActuation {
            profile,
            layer,
            actuation_mm: settings.actuation_mm,
            deadzone_mm: settings.deadzone_mm,
            physical_key_id: key,
        },
    }
}

pub enum PresetPlan {
    Mapping(crate::mapping::MappingPlan),
    /// Named overrides for the wired ISO swatch preview and table encoder.
    PerKeyBreathing(BTreeMap<String, super::ComposedKey>),
    StaticComposition(super::CompositionPreview),
    BuiltinPreview(BuiltinPreview),
    Operations(Vec<HardwareOperation>),
    LinkedBreathing(glospace_protocol::BreathingPreview),
    ReactivePreview(glospace_protocol::ReactivePreview),
    WavePreview(glospace_protocol::WavePreview),
    PatternPreview(super::PatternPreview),
}

impl PresetPlan {
    pub fn descriptions(&self) -> Vec<String> {
        let (description, [keybed, side], eligibility) = match self {
            Self::Mapping(plan) => return plan.descriptions(),
            Self::PerKeyBreathing(keys) => {
                let mut lines = vec!["Wired ISO · shared breathing speed and phase. Unlisted slots follow the unknown base.".into()];
                lines.extend(keys.iter().map(|(name, key)| key.description(name)));
                lines.push(super::composition::BREATHING_NOTE.into());
                return lines;
            }
            Self::StaticComposition(preview) => return preview.descriptions(),
            Self::Operations(ops) => {
                let mut lines: Vec<_> = ops.iter().map(HardwareOperation::description).collect();
                if let [HardwareOperation::SetPerKeyLighting { keys }] = ops.as_slice() {
                    if keys.iter().any(|k| k.physical_key_id == ISO_BADGE_LED) {
                        lines.push(format!("Badge uses wired ISO lighting slot {ISO_BADGE_LED}. This replaces the entire override table and leaves the base unchanged."));
                    }
                }
                return lines;
            }
            Self::LinkedBreathing(effect) => return vec![effect.to_string()],
            Self::BuiltinPreview(effect) => (
                effect.to_string(),
                effect.core_payloads(),
                effect.validate_apply(),
            ),
            Self::PatternPreview(effect) => (
                effect.to_string(),
                effect.core_payloads(),
                effect.validate_apply(),
            ),
            Self::WavePreview(effect) => (
                effect.to_string(),
                effect.core_payloads(),
                effect.validate_apply(),
            ),
            Self::ReactivePreview(effect) => (
                effect.to_string(),
                effect.core_payloads(),
                effect.validate_apply(),
            ),
        };
        let action = if eligibility.is_ok() {
            "manual Apply"
        } else {
            "offline keybed"
        };
        let mut details = vec![description, format!(
            "Report prefixes (report ID 00, then payload): {action} {:02X?}; CORE companion {:02X?} (never sent by this plan).",
            &keybed[..9], &side[..9]
        )];
        if let Err(reason) = eligibility {
            details.push(reason);
        }
        details
    }

    pub fn into_operations(self) -> Result<Vec<HardwareOperation>, String> {
        match self {
            Self::Mapping(_) => Err(crate::mapping::BLOCKED.into()),
            Self::BuiltinPreview(effect) => {
                effect.validate_apply()?;
                Ok(vec![HardwareOperation::SetBuiltinLighting(effect)])
            }
            Self::PatternPreview(effect) => {
                effect.validate_apply()?;
                Ok(vec![HardwareOperation::SetPatternLighting(effect)])
            }
            Self::WavePreview(effect) => {
                effect.validate_apply()?;
                Ok(vec![HardwareOperation::SetWaveLighting(effect)])
            }
            Self::PerKeyBreathing(entries) => {
                let mut seen = BTreeSet::new();
                let keys = entries
                    .into_iter()
                    .map(|(name, entry)| {
                        key(PresetKind::Lighting, KeyboardLayout::Iso, &name, &mut seen)
                            .map(|id| entry.wire(id))
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                let table = HardwareOperation::SetPerKeyLighting { keys };
                table.validate()?;
                Ok(vec![table])
            }
            Self::StaticComposition(preview) => preview.into_operations(),
            Self::Operations(operations) => Ok(operations),
            Self::LinkedBreathing(effect) => {
                Ok(vec![HardwareOperation::SetLinkedBreathing(effect)])
            }
            Self::ReactivePreview(effect) => {
                effect.validate_apply()?;
                Ok(vec![HardwareOperation::SetReactiveLighting(effect)])
            }
        }
    }
}

pub fn preset_operations(
    preset: &Preset,
    profile: u8,
    layer: u8,
) -> Result<Vec<HardwareOperation>, String> {
    let operations = preset_plan(preset, profile, layer)?.into_operations()?;
    for operation in &operations {
        operation.validate()?;
    }
    Ok(operations)
}

fn require_catalogue_target(preset: &Preset) -> Result<(), String> {
    if preset.layout != crate::model::KeyboardLayout::Iso {
        return Err("Onboard effect requires the 342D:E3F0 wired ISO preset layout".into());
    }
    Ok(())
}

/// Pure, fully validated selective plan. Never selects a profile, calibrates,
/// resets, or substitutes defaults for omitted groups.
pub fn preset_plan(preset: &Preset, profile: u8, layer: u8) -> Result<PresetPlan, String> {
    preset.validate_kind()?;
    glospace_protocol::profile_layer_to_fw_value(profile, layer).map_err(|e| e.to_string())?;
    if preset.kind == PresetKind::Mapping {
        return crate::mapping::MappingPlan::new(preset.layout, &preset.bindings, profile, layer)
            .map(PresetPlan::Mapping);
    }
    let mut operations = Vec::new();
    if let Some(rate_hz) = preset.polling_rate_hz {
        operations.push(HardwareOperation::SetPollingRate { profile, rate_hz });
    }
    if let Some(latency_ms) = preset.input_latency_ms {
        operations.push(HardwareOperation::SetInputLatency { latency_ms });
    }
    match &preset.performance {
        Some(PerformanceScope::All { settings }) => {
            operations.push(performance(settings, profile, layer, None))
        }
        Some(PerformanceScope::PerKey { keys }) => {
            if keys.is_empty() {
                return Err("Per-key performance table is empty".into());
            }
            let mut seen = BTreeSet::new();
            for (name, settings) in keys {
                operations.push(performance(
                    settings,
                    profile,
                    layer,
                    Some(key(preset.kind, preset.layout, name, &mut seen)?),
                ));
            }
        }
        None => {}
    }
    match &preset.lighting {
        Some(PresetLighting::StaticComposition {
            keybed,
            outer,
            outer_breathing_speed,
            outer_palette,
            outer_effect,
            keys,
        }) => {
            require_catalogue_target(preset)?;
            return super::CompositionPreview::new(
                keybed,
                outer,
                *outer_breathing_speed,
                *outer_palette,
                *outer_effect,
                keys,
            )
            .map(PresetPlan::StaticComposition);
        }
        Some(PresetLighting::Off {}) => {
            require_catalogue_target(preset)?;
            return Ok(PresetPlan::BuiltinPreview(BuiltinPreview::off()));
        }
        Some(
            scope @ (PresetLighting::GloriousMode { brightness, speed }
            | PresetLighting::AcidMode { brightness, speed }
            | PresetLighting::Rainbow { brightness, speed }
            | PresetLighting::HeartbeatSensor { brightness, speed }),
        ) => {
            require_catalogue_target(preset)?;
            let effect = match scope {
                PresetLighting::GloriousMode { .. } => PaletteEffect::GloriousMode,
                PresetLighting::AcidMode { .. } => PaletteEffect::AcidMode,
                PresetLighting::Rainbow { .. } => PaletteEffect::Rainbow,
                PresetLighting::HeartbeatSensor { .. } => PaletteEffect::HeartbeatSensor,
                _ => unreachable!("matched palette preset above"),
            };
            return effect
                .preview(*brightness, *speed)
                .map(PresetPlan::BuiltinPreview)
                .map_err(|e| e.to_string());
        }
        Some(
            scope @ (PresetLighting::SpiralingWave { color, speed }
            | PresetLighting::Matrix2 { color, speed }
            | PresetLighting::FastRunWithoutTrace { color, speed }
            | PresetLighting::DigitalTimes { color, speed }
            | PresetLighting::Kamehemeha { color, speed }
            | PresetLighting::Surmount { color, speed }
            | PresetLighting::Pingpong { color, speed }
            | PresetLighting::Matrix3 { color, speed }),
        ) => {
            require_catalogue_target(preset)?;
            let effect = match scope {
                PresetLighting::SpiralingWave { .. } => super::PatternEffect::SpiralingWave,
                PresetLighting::Matrix2 { .. } => super::PatternEffect::Matrix2,
                PresetLighting::Matrix3 { .. } => super::PatternEffect::Matrix3,
                PresetLighting::FastRunWithoutTrace { .. } => {
                    super::PatternEffect::FastRunWithoutTrace
                }
                PresetLighting::DigitalTimes { .. } => super::PatternEffect::DigitalTimes,
                PresetLighting::Kamehemeha { .. } => super::PatternEffect::Kamehemeha,
                PresetLighting::Surmount { .. } => super::PatternEffect::Surmount,
                PresetLighting::Pingpong { .. } => super::PatternEffect::Pingpong,
                _ => unreachable!("matched pattern preset above"),
            };
            return effect
                .preview(color.rgb, color.brightness, *speed)
                .map(PresetPlan::PatternPreview)
                .map_err(|e| e.to_string());
        }
        Some(PresetLighting::LinkedBreathing { color, speed }) => {
            if preset.layout != crate::model::KeyboardLayout::Iso {
                return Err(
                    "Linked Breathing requires the 342D:E3F0 wired ISO preset layout".into(),
                );
            }
            return glospace_protocol::BreathingPreview::new(color.rgb, color.brightness, *speed)
                .map(PresetPlan::LinkedBreathing)
                .map_err(|error| error.to_string());
        }
        Some(
            scope @ (PresetLighting::Wave1 { color, speed }
            | PresetLighting::Wave2 { color, speed }),
        ) => {
            if preset.layout != crate::model::KeyboardLayout::Iso {
                return Err("Wave lighting requires the 342D:E3F0 wired ISO preset layout".into());
            }
            let wave = if matches!(scope, PresetLighting::Wave1 { .. }) {
                super::WaveEffect::Wave1
            } else {
                super::WaveEffect::Wave2
            };
            return wave
                .preview(color.rgb, color.brightness, *speed)
                .map(PresetPlan::WavePreview)
                .map_err(|e| e.to_string());
        }
        Some(
            scope @ (PresetLighting::RippleGraff { color, speed }
            | PresetLighting::PassWithoutTrace { color, speed }),
        ) => {
            if preset.layout != crate::model::KeyboardLayout::Iso {
                return Err("Effect preview requires the 342D:E3F0 wired ISO preset layout".into());
            }
            let effect = if matches!(scope, PresetLighting::RippleGraff { .. }) {
                super::ReactiveEffect::RippleGraff
            } else {
                super::ReactiveEffect::PassWithoutTrace
            };
            return effect
                .preview(color.rgb, color.brightness, *speed)
                .map(PresetPlan::ReactivePreview)
                .map_err(|error| error.to_string());
        }
        Some(PresetLighting::Zones { keybed, side }) => {
            if keybed.is_none() && side.is_none() {
                return Err("Select at least one lighting zone".into());
            }
            for (target, color) in [
                (crate::model::LightingTarget::Keybed, keybed),
                (crate::model::LightingTarget::Side, side),
            ] {
                if let Some(color) = color {
                    operations.push(HardwareOperation::SetZoneLighting {
                        target,
                        red: color.rgb[0],
                        green: color.rgb[1],
                        blue: color.rgb[2],
                        brightness_percent: color.brightness,
                    });
                }
            }
        }
        Some(PresetLighting::Solid { color }) => operations.push(HardwareOperation::SetLighting {
            red: color.rgb[0],
            green: color.rgb[1],
            blue: color.rgb[2],
            brightness_percent: color.brightness,
        }),
        Some(PresetLighting::PerKey { keys }) if keys.values().any(|entry| entry.breathing) => {
            require_catalogue_target(preset)?;
            let mut seen = BTreeSet::new();
            let mut preview = BTreeMap::new();
            for (name, entry) in keys {
                key(preset.kind, preset.layout, name, &mut seen)?;
                preview.insert(name.clone(), super::ComposedKey::from_override(entry)?);
            }
            return Ok(PresetPlan::PerKeyBreathing(preview));
        }
        Some(PresetLighting::PerKey { keys }) => {
            let mut seen = BTreeSet::new();
            let keys = keys
                .iter()
                .map(|(name, color)| {
                    Ok(color.wire(key(preset.kind, preset.layout, name, &mut seen)?))
                })
                .collect::<Result<Vec<_>, String>>()?;
            operations.push(HardwareOperation::SetPerKeyLighting { keys });
        }
        None => {}
    }
    for operation in &operations {
        operation.validate()?;
    }
    Ok(PresetPlan::Operations(operations))
}

pub fn validate_device(preset: &Preset, device: &DeviceDescriptor) -> Result<(), String> {
    // Only the exact wired ISO model currently has verified protocol support.
    // Do not infer compatibility from a similar product name or logical layout.
    if device.vendor_id != glospace_protocol::VENDOR_ID
        || device.product_id != glospace_protocol::PRODUCT_ID
        || device.layout != "ISO"
        || preset.layout != crate::model::KeyboardLayout::Iso
    {
        return Err("Preset/device mismatch: manual application currently supports only the wired GMMK 3 PRO HE 75% ISO (342d:e3f0) with matching layout".into());
    }
    Ok(())
}

/// Shared by the UI and the locked pre-write check. RF 96a8 stores polling
/// at a fixed location. Only a polling-only plan may ignore the layer, never
/// the profile. A mixed plan must pass in full before even its first write.
pub fn preset_target_matches(
    operations: &[HardwareOperation],
    target: (u8, u8),
    active: (u8, u8),
) -> bool {
    use HardwareOperation::*;
    active.0 == target.0
        && active.0 < 3
        && active.1 < 3
        && target.1 < 3
        && !operations.is_empty()
        && operations.iter().all(|op| match op {
            SetPollingRate { profile, .. } => *profile == target.0,
            SetActuation { profile, layer, .. } | SetRapidTrigger { profile, layer, .. } => {
                (*profile, *layer) == target && target == active
            }
            SetInputLatency { .. }
            | SetLighting { .. }
            | SetPerKeyLighting { .. }
            | SetZoneLighting { .. }
            | SetLinkedBreathing(_)
            | SetBuiltinLighting(_)
            | SetWaveLighting(_)
            | SetReactiveLighting(_)
            | SetPatternLighting(_) => target == active,
            _ => false,
        })
}

/// All validation precedes device access. A single existing transaction protects
/// the read/check/write sequence against other GloSpace clients. Physical changes
/// remain possible; recheck before each operation and stop without retry/rollback.
pub fn apply_preset(
    config: &crate::model::AppConfig,
    preset: &Preset,
    descriptor: &DeviceDescriptor,
    profile: u8,
    layer: u8,
    progress: &mut dyn FnMut(crate::shared_solid::Stage),
) -> Result<String, String> {
    preset.validate()?;
    validate_device(preset, descriptor)?;
    let planner = crate::planner::Planner::new(config, &descriptor.id, (profile, layer))?;
    let operations = planner.review(preset)?.into_manual()?;
    if operations.is_empty() {
        return Ok("Preset leaves all settings unchanged".into());
    }
    apply_selected(config, descriptor, (profile, layer), &operations, progress)
}

/// Shared locked executor for selective jobs and raw addressed CLI settings.
/// One shared Solid leaves here for its own path and reports `progress`.
pub fn apply_selected(
    config: &crate::model::AppConfig,
    descriptor: &DeviceDescriptor,
    target: (u8, u8),
    operations: &[HardwareOperation],
    progress: &mut dyn FnMut(crate::shared_solid::Stage),
) -> Result<String, String> {
    crate::planner::Planner::new(config, &descriptor.id, target)?.check_manual(operations)?;
    if descriptor.vendor_id != glospace_protocol::VENDOR_ID
        || descriptor.product_id != glospace_protocol::PRODUCT_ID
        || descriptor.layout != "ISO"
    {
        return Err("Unsupported manual target".into());
    }
    crate::shared_solid::permitted(operations)?;
    if let Some(color) = crate::planner::shared_solid(operations)? {
        crate::shared_solid::apply(descriptor, target, color, progress)?;
        return Ok(crate::shared_solid::COMPLETED.into());
    }
    let device = crate::backend::discovery::open_selected(descriptor)?;
    let scope = if operations
        .iter()
        .all(|op| matches!(op, HardwareOperation::SetPollingRate { .. }))
    {
        glospace_protocol::Target::Profile(target.0)
    } else {
        glospace_protocol::Target::Pair(target.0, target.1)
    };
    device.submit(scope, || {
        guarded_apply(
            operations,
            target,
            || {
                let response = device.get_profile().map_err(|e| e.to_string())?;
                active_tuple_for_apply(&response)
            },
            |operation| {
                crate::backend::execute_sequence_on_device(
                    &device,
                    std::slice::from_ref(operation),
                    |_, _| {},
                )
                .map(|_| ())
            },
        )
    })?;
    Ok("Preset commands sent. Hardware behavior/persistence are not verified by a successful write.".into())
}

pub(crate) fn active_tuple_for_apply(response: &[u8]) -> Result<(u8, u8), String> {
    if response.len() != 65 {
        return Err("Incomplete active profile/layer report".into());
    }
    GmmkDevice::parse_profile_response(response).map_err(|e| e.to_string())
}

pub(super) fn guarded_apply(
    operations: &[HardwareOperation],
    target: (u8, u8),
    mut read: impl FnMut() -> Result<(u8, u8), String>,
    mut write: impl FnMut(&HardwareOperation) -> Result<(), String>,
) -> Result<(), String> {
    for operation in operations {
        operation.validate()?;
    }
    if !preset_target_matches(operations, target, target) {
        return Err("Inconsistent operation target".into());
    }
    let rate_only = operations
        .iter()
        .all(|op| matches!(op, HardwareOperation::SetPollingRate { .. }));
    for (index, operation) in operations.iter().enumerate() {
        let result = read().and_then(|active| {
            if active.0 != target.0 || active.1 >= 3 || (!rate_only && active.1 != target.1) {
                return Err("Active profile/layer differs from the requested target".into());
            }
            write(operation)
        });
        if let Err(error) = result {
            return Err(format!("Stopped after {index} completed operation(s): {error}. No automatic retry or rollback; hardware may be partially updated."));
        }
    }
    Ok(())
}
