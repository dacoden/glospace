// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
//! Lossless split of version 3 mixed presets. Never writes a file or hardware.
use super::{Preset, PresetKind};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn split_legacy(mut value: Value) -> Result<Vec<Preset>, String> {
    let object = value
        .as_object_mut()
        .ok_or("Legacy preset must be an object")?;
    if object.contains_key("kind") {
        return Err("Legacy preset unexpectedly contains a kind field".into());
    }
    object.insert("kind".into(), "performance".into());
    let mut performance: Preset = serde_json::from_value(value).map_err(|e| e.to_string())?;
    let lighting = performance.lighting.take();
    let has_performance = performance.performance.is_some()
        || performance.input_latency_ms.is_some()
        || performance.polling_rate_hz.is_some();
    let mut result = Vec::new();
    if has_performance || lighting.is_none() {
        result.push(performance.clone());
    }
    if let Some(lighting) = lighting {
        let mut preset = Preset::empty(&performance.name, performance.layout);
        preset.kind = PresetKind::Lighting;
        preset.description = performance.description;
        preset.lighting = Some(lighting);
        result.push(preset);
    }
    for preset in &result {
        preset.validate()?;
    }
    Ok(result)
}

pub(super) fn lighting_id(id: &str, used: &BTreeSet<String>) -> String {
    // IDs are ASCII; keep within the public 128-byte bound even after suffixing.
    let base: String = id.chars().take(100).collect();
    let mut candidate = format!("{base}-lighting");
    let mut index = 2;
    while used.contains(&candidate) {
        candidate = format!("{base}-lighting-{index}");
        index += 1;
    }
    candidate
}

pub(crate) fn migrate_config(value: &mut Value) -> Result<(), String> {
    if value.get("version").and_then(Value::as_u64).unwrap_or(2) >= 4 {
        return Ok(());
    }
    let Some(presets) = value.get("presets") else {
        return Ok(());
    };
    let presets = presets.as_object().ok_or("Invalid legacy preset library")?;
    let mut used: BTreeSet<String> = presets.keys().cloned().collect();
    let mut migrated = BTreeMap::new();
    let mut lighting_ids = BTreeMap::new();
    for (id, raw) in presets {
        for (index, preset) in split_legacy(raw.clone())?.into_iter().enumerate() {
            let new_id = if index == 0 {
                id.clone()
            } else {
                lighting_id(id, &used)
            };
            used.insert(new_id.clone());
            if preset.kind == PresetKind::Lighting {
                lighting_ids.insert(id.clone(), new_id.clone());
            }
            migrated.insert(new_id, preset);
        }
    }
    let mut performance: BTreeMap<String, BTreeMap<u8, super::Assignment>> =
        serde_json::from_value(
            value
                .get("preset_assignments")
                .cloned()
                .unwrap_or_else(|| serde_json::json!({})),
        )
        .map_err(|e| e.to_string())?;
    let mut lighting = BTreeMap::new();
    for (device, slots) in &mut performance {
        let mut light_slots = BTreeMap::new();
        slots.retain(|slot, assignment| {
            if let Some(id) = lighting_ids.get(&assignment.preset_id) {
                light_slots.insert(
                    *slot,
                    super::Assignment {
                        preset_id: id.clone(),
                        layer: assignment.layer,
                    },
                );
            }
            migrated
                .get(&assignment.preset_id)
                .is_none_or(|p| p.kind == PresetKind::Performance)
        });
        if !light_slots.is_empty() {
            lighting.insert(device.clone(), light_slots);
        }
    }
    performance.retain(|_, slots| !slots.is_empty());
    value["presets"] = serde_json::to_value(migrated).map_err(|e| e.to_string())?;
    value["preset_assignments"] = serde_json::to_value(performance).map_err(|e| e.to_string())?;
    value["lighting_preset_assignments"] =
        serde_json::to_value(lighting).map_err(|e| e.to_string())?;
    Ok(())
}
