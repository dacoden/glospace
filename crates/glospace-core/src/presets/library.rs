// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
use super::{Assignment, Preset, PresetKind};
use crate::model::AppConfig;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, io::Read, path::Path};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PortablePreset {
    format: String,
    version: u32,
    model: String,
    preset: Preset,
}

impl Preset {
    pub fn to_json(&self) -> Result<String, String> {
        self.validate()?;
        serde_json::to_string_pretty(&PortablePreset {
            format: "glospace-preset".into(),
            version: 2,
            model: "gmmk3-pro-he-75-wired".into(),
            preset: self.clone(),
        })
        .map_err(|e| e.to_string())
    }

    pub fn from_json(json: &str) -> Result<Self, String> {
        let mut presets = parse_import(json)?;
        if presets.len() != 1 {
            return Err(
                "Legacy file contains both kinds; import it as new presets to split safely".into(),
            );
        }
        Ok(presets.remove(0))
    }

    fn parse_current(json: &str) -> Result<Self, String> {
        if json.len() > 1024 * 1024 {
            return Err("Preset exceeds 1 MiB safety limit".into());
        }
        let document: PortablePreset = serde_json::from_str(json).map_err(|e| e.to_string())?;
        if document.format != "glospace-preset"
            || document.version != 2
            || document.model != "gmmk3-pro-he-75-wired"
        {
            return Err("Unsupported preset format, version or hardware model".into());
        }
        document.preset.validate()?;
        Ok(document.preset)
    }

    pub fn import(path: &Path) -> Result<Self, String> {
        let mut text = String::new();
        std::fs::File::open(path)
            .map_err(|e| e.to_string())?
            .take(1024 * 1024 + 1)
            .read_to_string(&mut text)
            .map_err(|e| e.to_string())?;
        Self::from_json(&text)
    }

    /// Atomically create a new export, never overwrite existing files/symlinks.
    pub fn export(&self, path: &Path) -> Result<(), String> {
        export_new(path, &self.to_json()?)
    }
}

pub fn parse_import(json: &str) -> Result<Vec<Preset>, String> {
    if json.len() > 1024 * 1024 {
        return Err("Preset exceeds 1 MiB safety limit".into());
    }
    super::parse_unique_json(json)?;
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Document {
        format: String,
        version: u32,
        model: String,
        preset: serde_json::Value,
    }
    let document: Document = serde_json::from_str(json).map_err(|e| e.to_string())?;
    if document.format != "glospace-preset" || document.model != "gmmk3-pro-he-75-wired" {
        return Err("Unsupported preset format or model".into());
    }
    match document.version {
        1 => super::migration::split_legacy(document.preset),
        2 => Ok(vec![Preset::parse_current(json)?]),
        _ => Err("Unsupported preset version".into()),
    }
}

pub fn read_import(path: &Path) -> Result<Vec<Preset>, String> {
    let mut text = String::new();
    std::fs::File::open(path)
        .map_err(|e| e.to_string())?
        .take(1024 * 1024 + 1)
        .read_to_string(&mut text)
        .map_err(|e| e.to_string())?;
    parse_import(&text)
}

fn validate_id(id: &str) -> Result<(), String> {
    if id.is_empty()
        || id.len() > 128
        || !id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-_".contains(&c))
    {
        return Err("Preset ID must contain 1–128 ASCII letters, digits, '-' or '_'".into());
    }
    Ok(())
}

impl AppConfig {
    pub fn assignments(&self, kind: PresetKind) -> &BTreeMap<String, BTreeMap<u8, Assignment>> {
        match kind {
            PresetKind::Performance => &self.preset_assignments,
            PresetKind::Lighting => &self.lighting_preset_assignments,
            PresetKind::Mapping => &self.mapping_preset_assignments,
        }
    }
    fn assignments_mut(
        &mut self,
        kind: PresetKind,
    ) -> &mut BTreeMap<String, BTreeMap<u8, Assignment>> {
        match kind {
            PresetKind::Performance => &mut self.preset_assignments,
            PresetKind::Lighting => &mut self.lighting_preset_assignments,
            PresetKind::Mapping => &mut self.mapping_preset_assignments,
        }
    }
    fn preset_is_assigned(&self, id: &str) -> bool {
        [
            PresetKind::Performance,
            PresetKind::Lighting,
            PresetKind::Mapping,
        ]
        .into_iter()
        .any(|kind| {
            self.assignments(kind)
                .values()
                .any(|slots| slots.values().any(|a| a.preset_id == id))
        })
    }

    pub fn import_presets(
        &mut self,
        id: &str,
        presets: Vec<Preset>,
    ) -> Result<Vec<String>, String> {
        if presets.is_empty() || presets.len() > 2 {
            return Err("Invalid portable preset bundle".into());
        }
        let mut copy = self.clone();
        let mut ids = Vec::new();
        for (index, preset) in presets.into_iter().enumerate() {
            let new_id = if index == 0 {
                id.to_owned()
            } else {
                super::migration::lighting_id(id, &copy.presets.keys().cloned().collect())
            };
            copy.insert_preset(&new_id, preset)?;
            ids.push(new_id);
        }
        *self = copy;
        Ok(ids)
    }

    pub fn restore_template(&mut self, id: &str, template: &str) -> Result<(), String> {
        let current = self.presets.get(id).ok_or("Preset not found")?;
        if current.kind != PresetKind::Performance {
            return Err("Performance templates cannot replace a lighting preset".into());
        }
        let mut restored = super::performance_templates()
            .remove(template)
            .ok_or("Unknown performance template")?;
        restored.name = current.name.clone();
        restored.layout = current.layout;
        self.update_preset(id, restored)
    }
    pub fn validate_presets(&self) -> Result<(), String> {
        self.validate_macros()?;
        for device in self.devices.values() {
            for profile in &device.profiles {
                for layer in &profile.layers {
                    if !layer.bindings.is_empty() {
                        crate::mapping::MappingPlan::new(profile.layout, &layer.bindings, 0, 0)?;
                    }
                }
                for scope in profile.lighting_effect.iter().chain(
                    profile
                        .layers
                        .iter()
                        .flat_map(|l| l.lighting.iter().chain(&l.retained_lighting)),
                ) {
                    let mut preset = Preset::empty("Profile lighting", profile.layout);
                    preset.kind = PresetKind::Lighting;
                    preset.lighting = Some(scope.clone());
                    preset.validate()?;
                }
            }
        }
        for (id, preset) in &self.presets {
            validate_id(id)?;
            preset.validate().map_err(|e| format!("Preset {id}: {e}"))?;
        }
        for kind in [
            PresetKind::Performance,
            PresetKind::Lighting,
            PresetKind::Mapping,
        ] {
            for (device, assignments) in self.assignments(kind) {
                for (&profile, assignment) in assignments {
                    self.validate_assignment(device, profile, assignment)?;
                    if self.presets[&assignment.preset_id].kind != kind {
                        return Err("Assignment kind does not match preset".into());
                    }
                }
            }
        }
        Ok(())
    }

    /// Shared read-only summary for GUI, CLI and daemon consumers. A matching
    /// assignment does not prove that its settings are present on hardware.
    pub fn assignment_summary(&self, device: &str, profile: u8, layer: u8) -> Option<String> {
        let (id, preset) = self.assigned_preset(device, profile, layer)?;
        Some(format!(
            "{} ({id}); assignment only, not verified as applied",
            preset.name
        ))
    }

    fn validate_assignment(
        &self,
        device: &str,
        profile: u8,
        assignment: &Assignment,
    ) -> Result<(), String> {
        glospace_protocol::profile_layer_to_fw_value(profile, assignment.layer)
            .map_err(|e| e.to_string())?;
        let saved = self
            .devices
            .get(device)
            .and_then(|d| d.profiles.get(usize::from(profile)))
            .ok_or("Assignment requires an existing device/profile in the saved config")?;
        let preset = self
            .presets
            .get(&assignment.preset_id)
            .ok_or("Assignment references a missing preset")?;
        if saved.layout != preset.layout {
            return Err("Preset layout differs from the assigned profile layout".into());
        }
        Ok(())
    }

    pub fn insert_preset(&mut self, id: &str, preset: Preset) -> Result<(), String> {
        validate_id(id)?;
        self.check_references(&preset.bindings)?;
        preset.validate()?;
        if self.presets.contains_key(id) {
            return Err("Preset ID already exists; use update or choose another ID".into());
        }
        self.presets.insert(id.into(), preset);
        Ok(())
    }

    pub fn update_preset(&mut self, id: &str, preset: Preset) -> Result<(), String> {
        self.check_references(&preset.bindings)?;
        preset.validate()?;
        let previous = self.presets.get(id).ok_or("Preset not found")?;
        crate::mapping::check_preserved(&previous.bindings, &preset.bindings)?;
        if previous.kind != preset.kind {
            return Err("Cannot change a preset's kind; create a separate preset".into());
        }
        if previous.layout != preset.layout && self.preset_is_assigned(id) {
            return Err("Unassign this preset before changing its layout".into());
        }
        self.presets.insert(id.into(), preset);
        Ok(())
    }

    pub fn rename_preset(&mut self, id: &str, name: &str) -> Result<(), String> {
        let mut preset = self.presets.get(id).ok_or("Preset not found")?.clone();
        preset.name = name.into();
        self.update_preset(id, preset)
    }

    pub fn duplicate_preset(&mut self, source: &str, id: &str, name: &str) -> Result<(), String> {
        let mut preset = self.presets.get(source).ok_or("Preset not found")?.clone();
        preset.name = name.into();
        self.insert_preset(id, preset)
    }

    pub fn delete_preset(&mut self, id: &str) -> Result<(), String> {
        if self.preset_is_assigned(id) {
            return Err("Preset is assigned; unassign it before deletion".into());
        }
        self.presets.remove(id).ok_or("Preset not found")?;
        Ok(())
    }

    pub fn assign_preset(
        &mut self,
        device: &str,
        profile: u8,
        preset_id: &str,
        layer: u8,
    ) -> Result<(), String> {
        let assignment = Assignment {
            preset_id: preset_id.into(),
            layer,
        };
        self.validate_assignment(device, profile, &assignment)?;
        let kind = self.presets[preset_id].kind;
        self.assignments_mut(kind)
            .entry(device.into())
            .or_default()
            .insert(profile, assignment);
        Ok(())
    }

    pub fn unassign_preset(&mut self, device: &str, profile: u8) -> Result<(), String> {
        self.unassign_preset_kind(PresetKind::Performance, device, profile)
    }

    pub fn unassign_preset_kind(
        &mut self,
        kind: PresetKind,
        device: &str,
        profile: u8,
    ) -> Result<(), String> {
        glospace_protocol::validate_profile(profile).map_err(|e| e.to_string())?;
        if let Some(slots) = self.assignments_mut(kind).get_mut(device) {
            slots.remove(&profile);
        }
        self.assignments_mut(kind)
            .retain(|_, slots| !slots.is_empty());
        Ok(())
    }

    pub fn assigned_preset(&self, device: &str, profile: u8, layer: u8) -> Option<(&str, &Preset)> {
        self.assigned_preset_kind(PresetKind::Performance, device, profile, layer)
    }

    pub fn assigned_preset_kind(
        &self,
        kind: PresetKind,
        device: &str,
        profile: u8,
        layer: u8,
    ) -> Option<(&str, &Preset)> {
        let assignment = self.assignments(kind).get(device)?.get(&profile)?;
        if assignment.layer != layer {
            return None;
        }
        Some((
            &assignment.preset_id,
            self.presets.get(&assignment.preset_id)?,
        ))
    }
}

pub(crate) fn starters() -> BTreeMap<String, Preset> {
    super::schema::starters()
}

pub(crate) fn export_new(path: &Path, json: &str) -> Result<(), String> {
    use std::io::Write;
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut file = tempfile::NamedTempFile::new_in(parent).map_err(|e| e.to_string())?;
    file.write_all(json.as_bytes()).map_err(|e| e.to_string())?;
    file.as_file().sync_all().map_err(|e| e.to_string())?;
    file.persist_noclobber(path).map_err(|e| e.to_string())?;
    Ok(())
}
