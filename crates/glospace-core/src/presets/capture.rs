// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::model::{
    DeviceSettings, KeyPerformanceSettings, KeyTargetMode, LightingChoice, LightingMode,
    LightingTarget,
};

impl From<&KeyPerformanceSettings> for Performance {
    fn from(s: &KeyPerformanceSettings) -> Performance {
        Performance {
            actuation_mm: s.actuation_mm,
            deadzone_mm: s.deadzone_mm,
            rapid_trigger: s.rapid_trigger.enabled.then_some(Trigger {
                press_mm: s.rapid_trigger.press_sensitivity_mm,
                release_mm: s.rapid_trigger.release_sensitivity_mm,
            }),
        }
    }
}
fn color(s: LightingChoice) -> Color {
    Color {
        rgb: s.color,
        brightness: s.brightness,
    }
}

impl Preset {
    /// Capture saved/draft software values, NOT a hardware readback.
    pub fn from_settings(
        name: &str,
        kind: PresetKind,
        device: &DeviceSettings,
    ) -> Result<Self, String> {
        let preset = Self::profile_draft(name, kind, device)?;
        preset.validate()?;
        Ok(preset)
    }

    /// Keep incomplete legacy maps editable. Validate again before saving or sending.
    pub fn profile_draft(
        name: &str,
        kind: PresetKind,
        device: &DeviceSettings,
    ) -> Result<Self, String> {
        let profile = device
            .profiles
            .get(device.selected_profile)
            .ok_or("Invalid editing profile")?;
        Self::capture_profile(name, kind, profile, device.selected_layer)
    }

    /// Use the requested indices, never the serialized last-open pair. Excluded
    /// groups retain their saved values without entering the workspace plan.
    /// The caller decides whether polling is part of an explicit user edit.
    pub fn workspace_draft(
        kind: PresetKind,
        profile: &crate::model::ProfileSettings,
        layer_index: usize,
    ) -> Result<Self, String> {
        let mut preset = Self::capture_profile("Profile settings", kind, profile, layer_index)?;
        let layer = &profile.layers[layer_index];
        if layer.omit_travel {
            preset.performance = None;
        }
        if layer.omit_latency {
            preset.input_latency_ms = None;
        }
        Ok(preset)
    }

    fn capture_profile(
        name: &str,
        kind: PresetKind,
        profile: &crate::model::ProfileSettings,
        layer_index: usize,
    ) -> Result<Self, String> {
        let layer = profile
            .layers
            .get(layer_index)
            .ok_or("Invalid editing layer")?;
        let mut preset = Self::empty(name, profile.layout);
        preset.kind = kind;
        match kind {
            PresetKind::Mapping => preset.bindings = layer.bindings.clone(),
            PresetKind::Performance => {
                preset.performance = Some(match layer.target_mode {
                    KeyTargetMode::All => PerformanceScope::All {
                        settings: Performance::from(&layer.global_settings()),
                    },
                    KeyTargetMode::PerKey => PerformanceScope::PerKey {
                        keys: layer
                            .per_key
                            .iter()
                            .map(|(key, settings)| (key.clone(), Performance::from(settings)))
                            .collect(),
                    },
                });
                preset.input_latency_ms = Some(layer.input_latency_ms);
                preset.polling_rate_hz = Some(profile.polling_rate_hz);
            }
            PresetKind::Lighting => {
                if let Some(effect) = layer.lighting.as_ref().or(profile.lighting_effect.as_ref()) {
                    preset.lighting = Some(effect.clone());
                    return Ok(preset);
                }
                let lighting = &profile.lighting;
                preset.lighting = Some(match lighting.mode {
                    LightingMode::PerKey => {
                        if lighting.target != LightingTarget::Both {
                            return Err("Per-key updates replace a shared table; select Both or a solid effect".into());
                        }
                        PresetLighting::PerKey {
                            keys: lighting
                                .per_key
                                .iter()
                                .map(|(key, choice)| (key.clone(), color(*choice).into()))
                                .collect(),
                        }
                    }
                    LightingMode::All
                        if lighting.target == LightingTarget::Both
                            && lighting.side_palette.is_none() =>
                    {
                        PresetLighting::Solid {
                            color: color(lighting.palette),
                        }
                    }
                    LightingMode::All => PresetLighting::Zones {
                        keybed: (lighting.target != LightingTarget::Side)
                            .then_some(color(lighting.palette)),
                        side: (lighting.target != LightingTarget::Keybed)
                            .then_some(color(lighting.side_palette.unwrap_or(lighting.palette))),
                    },
                });
            }
        }
        Ok(preset)
    }

    /// Update just the represented software categories. Never opens a device.
    pub fn save_to_profile(&self, device: &mut DeviceSettings) -> Result<(), String> {
        self.store_at(
            device,
            device.selected_profile,
            device.selected_layer,
            false,
        )
    }

    /// Merge a fully transmitted library operation into its captured target.
    /// Omitted settings and unaddressed keys keep their previous values.
    pub fn record_applied(
        &self,
        device: &mut DeviceSettings,
        profile: usize,
        layer: usize,
    ) -> Result<(), String> {
        self.store_at(device, profile, layer, true)
    }

    fn store_at(
        &self,
        device: &mut DeviceSettings,
        p: usize,
        l: usize,
        merge: bool,
    ) -> Result<(), String> {
        self.validate()?;
        if p >= crate::model::PROFILE_COUNT || l >= crate::model::LAYER_COUNT {
            return Err("Invalid target".into());
        }
        let profile = device.profiles.get_mut(p).ok_or("Unknown profile")?;
        if self.layout != profile.layout {
            return Err("Profile layout changed".into());
        }
        match self.kind {
            PresetKind::Mapping => {
                if merge {
                    return Err(crate::mapping::BLOCKED.into());
                }
                let layer = profile.layers.get_mut(l).ok_or("Unknown layer")?;
                crate::mapping::check_preserved(&layer.bindings, &self.bindings)?;
                layer.bindings.clone_from(&self.bindings);
            }
            PresetKind::Lighting => {
                let effect = self.lighting.as_ref().ok_or("Choose lighting first")?;
                let previous = Self::workspace_draft(PresetKind::Lighting, profile, l)?.lighting;
                let layer = &mut profile.layers[l];
                use PresetLighting::{PerKey, Solid, StaticComposition};
                let keep = |item: &PresetLighting| match effect {
                    // Both operations replace the base and the table.
                    Solid { .. } | StaticComposition { .. } => false,
                    PerKey { .. } => !matches!(item, PerKey { .. }),
                    _ => matches!(item, PerKey { .. } | StaticComposition { .. }),
                };
                layer.retained_lighting = previous
                    .filter(keep)
                    .or_else(|| layer.retained_lighting.take().filter(keep));
                layer.lighting = Some(effect.clone());
            }
            PresetKind::Performance => {
                let layer = profile.layers.get_mut(l).ok_or("Unknown layer")?;
                if let Some(hz) = self.polling_rate_hz {
                    profile.polling_rate_hz = hz;
                    profile.polling_selected = true;
                }
                if !merge || self.input_latency_ms.is_some() {
                    layer.omit_latency = self.input_latency_ms.is_none();
                }
                if let Some(ms) = self.input_latency_ms {
                    layer.input_latency_ms = ms;
                }
                if !merge || self.performance.is_some() {
                    layer.omit_travel = self.performance.is_none();
                }
                match &self.performance {
                    Some(PerformanceScope::All { settings }) => {
                        layer.target_mode = KeyTargetMode::All;
                        layer.set_global_settings(settings.key_settings(layer.global_settings()));
                    }
                    Some(PerformanceScope::PerKey { keys }) => {
                        if !merge || layer.target_mode != KeyTargetMode::PerKey {
                            layer.per_key.retain(|id, _| keys.contains_key(id));
                        }
                        layer.target_mode = KeyTargetMode::PerKey;
                        for (id, value) in keys {
                            let old = layer.per_key.entry(id.clone()).or_default();
                            *old = value.key_settings(std::mem::take(old));
                        }
                    }
                    None => {}
                }
            }
        }
        Ok(())
    }
}

impl Performance {
    pub fn key_settings(&self, mut value: KeyPerformanceSettings) -> KeyPerformanceSettings {
        value.actuation_mm = self.actuation_mm;
        value.deadzone_mm = self.deadzone_mm;
        value.rapid_trigger.enabled = self.rapid_trigger.is_some();
        if let Some(rt) = &self.rapid_trigger {
            value.rapid_trigger.press_sensitivity_mm = rt.press_mm;
            value.rapid_trigger.release_sensitivity_mm = rt.release_mm;
        }
        value
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{AppConfig, KeyboardLayout};

    #[test]
    fn profile_effects_roundtrip_without_replaying_old_solid_or_changing_library() {
        let mut config = AppConfig::default();
        config.ensure_device("board", KeyboardLayout::Iso);
        let library = config.presets.clone();
        let device = config.device_mut("board").unwrap();
        let old = device.profile().lighting.clone();
        let mut draft = Preset::from_settings("Lighting", PresetKind::Lighting, device).unwrap();
        let original = draft.clone();
        draft.lighting = Some(PresetLighting::LinkedBreathing {
            color: Color {
                rgb: [4, 8, 255],
                brightness: 41,
            },
            speed: 74,
        });
        draft.save_to_profile(device).unwrap();
        assert_eq!(device.profile().lighting, old);
        assert!(crate::full_profile_operations(device).is_err());
        let mut restored: AppConfig =
            serde_json::from_str(&serde_json::to_string(&config).unwrap()).unwrap();
        restored.validate_presets().unwrap();
        assert_eq!(restored.presets, library);
        let device = restored.device_mut("board").unwrap();
        assert_eq!(
            Preset::from_settings("Lighting", PresetKind::Lighting, device).unwrap(),
            draft
        );
        device.selected_layer = 1;
        assert_eq!(
            Preset::from_settings("Lighting", PresetKind::Lighting, device).unwrap(),
            original
        );
        device.selected_profile = 1;
        assert_eq!(
            Preset::from_settings("Lighting", PresetKind::Lighting, device).unwrap(),
            original
        );
        device.selected_profile = 0;
        original.save_to_profile(device).unwrap();
        assert!(device.profile().lighting_effect.is_none());
        assert!(crate::full_profile_operations(device).is_ok());
    }
    #[test]
    fn applied_sparse_changes_preserve_untouched_keys_and_categories() {
        let mut device = DeviceSettings::default();
        let mut patch = Preset::empty("Patch", KeyboardLayout::Iso);
        let key = |id: &str| PerformanceScope::PerKey {
            keys: [(
                id.to_string(),
                Performance::from(&KeyPerformanceSettings::default()),
            )]
            .into(),
        };
        patch.performance = Some(key("KeyA"));
        patch.input_latency_ms = Some(16);
        patch.record_applied(&mut device, 1, 2).unwrap();
        patch.performance = Some(key("KeyS"));
        patch.input_latency_ms = None;
        patch.polling_rate_hz = Some(4000);
        patch.record_applied(&mut device, 1, 2).unwrap();
        let profile = &device.profiles[1];
        assert_eq!(profile.layers[2].per_key.len(), 2);
        assert_eq!(profile.layers[2].input_latency_ms, 16);
        assert!(!profile.layers[2].omit_latency);
        assert!(profile.polling_selected);
        for l in 0..3 {
            assert_eq!(
                Preset::workspace_draft(PresetKind::Performance, profile, l)
                    .unwrap()
                    .polling_rate_hz,
                Some(4000)
            );
        }
        assert_eq!(device.profile(), &crate::model::ProfileSettings::default());
    }

    #[test]
    fn saved_table_and_shared_effect_survive_alternating_operations() {
        let mut device = DeviceSettings::default();
        let mut p = Preset::profile_draft("Colors", PresetKind::Lighting, &device).unwrap();
        let solid = p.lighting.clone();
        let table = PresetLighting::PerKey {
            keys: [(
                "Badge".to_string(),
                KeyOverride {
                    rgb: [220, 8, 2],
                    brightness: 72,
                    breathing: true,
                },
            )]
            .into(),
        };
        let base = PresetLighting::Rainbow {
            brightness: 80,
            speed: 50,
        };
        for scope in [&table, &base, &table] {
            p.lighting = Some(scope.clone());
            p.record_applied(&mut device, 0, 0).unwrap();
        }
        assert_eq!(device.layer().lighting, Some(table));
        assert_eq!(device.layer().retained_lighting, Some(base));
        p.lighting = solid;
        p.record_applied(&mut device, 0, 0).unwrap();
        assert!(device.layer().retained_lighting.is_none());
    }

    #[test]
    fn saving_a_steady_badge_keeps_the_validated_lighting_slot() {
        let mut device = DeviceSettings::new(KeyboardLayout::Iso);
        let mut draft = Preset::profile_draft("Lighting", PresetKind::Lighting, &device).unwrap();
        draft.lighting = Some(PresetLighting::PerKey {
            keys: [(
                "Badge".into(),
                Color {
                    rgb: [45, 98, 36],
                    brightness: 70,
                }
                .into(),
            )]
            .into(),
        });
        draft.save_to_profile(&mut device).unwrap();
        let restored = Preset::profile_draft("Lighting", PresetKind::Lighting, &device).unwrap();
        assert_eq!(draft, restored);
        assert!(
            matches!(preset_operations(&restored, 0, 0).unwrap().as_slice(),
            [crate::HardwareOperation::SetPerKeyLighting { keys }] if keys.len() == 1 && keys[0].physical_key_id == 84)
        );
        assert!(crate::full_profile_operations(&device).is_err());
    }
    #[test]
    fn profile_performance_save_respects_exclusions_and_layer_scope() {
        let mut device = DeviceSettings::new(KeyboardLayout::Iso);
        let mut p = Preset::empty("Performance", KeyboardLayout::Iso);
        p.input_latency_ms = Some(16);
        p.polling_rate_hz = Some(4000);
        let before = device.layer().global_settings();
        p.save_to_profile(&mut device).unwrap();
        assert_eq!(device.layer().global_settings(), before);
        assert!(device.layer().omit_travel);
        assert_eq!(device.layer().input_latency_ms, 16);
        device.selected_layer = 2;
        assert_eq!(device.layer().input_latency_ms, 2);
        assert_eq!(device.profile().polling_rate_hz, 4000);
        p.polling_rate_hz = Some(1000);
        assert!(p.save_to_profile(&mut device).is_err());
        assert_eq!(device.profile().polling_rate_hz, 4000);
        assert_eq!(device.layer().input_latency_ms, 2);
    }

    #[test]
    fn a_retained_global_threshold_is_not_evidence_for_unlisted_keys() {
        let mut device = DeviceSettings::new(KeyboardLayout::Iso);
        let layer = device.layer_mut();
        layer.actuation_mm = 2.5;
        layer.target_mode = KeyTargetMode::PerKey;
        layer.omit_latency = true;
        let mut selected = KeyPerformanceSettings::default();
        selected.rapid_trigger.enabled = true;
        layer.per_key.insert("F3".into(), selected);

        let raw = serde_json::to_string(&device).unwrap();
        let loaded: DeviceSettings = serde_json::from_str(&raw).unwrap();
        assert_eq!(loaded.layer().actuation_mm, 2.5);
        let mut draft =
            Preset::workspace_draft(PresetKind::Performance, loaded.profile(), 0).unwrap();
        draft.polling_rate_hz = None;
        // F4 is omitted, even though the retained all-key value has RT off.
        assert!(matches!(
            preset_operations(&draft, 0, 0).unwrap().as_slice(),
            [crate::HardwareOperation::SetRapidTrigger {
                physical_key_id: Some(24),
                ..
            }]
        ));
    }

    #[test]
    fn workspace_loading_preserves_exclusions_without_changing_full_capture() {
        let mut device = DeviceSettings::default();
        device.profile_mut().polling_rate_hz = 4000;
        device.layer_mut().omit_latency = true;
        device.layer_mut().omit_travel = true;
        let raw = serde_json::to_string(&device).unwrap();
        let loaded: DeviceSettings = serde_json::from_str(&raw).unwrap();
        let performance = PresetKind::Performance;
        let layer = Preset::workspace_draft(performance, loaded.profile(), 0).unwrap();
        assert!(layer.performance.is_none() && layer.input_latency_ms.is_none());
        assert_eq!(layer.polling_rate_hz, Some(4000));
        let full = Preset::from_settings("Full capture", performance, &loaded).unwrap();
        assert!(full.performance.is_some() && full.input_latency_ms == Some(2));
        let other = Preset::workspace_draft(performance, loaded.profile(), 1).unwrap();
        assert!(other.performance.is_some() && other.input_latency_ms == Some(2));
        assert!(Preset::workspace_draft(performance, loaded.profile(), usize::MAX).is_err());
        let mut invalid = layer;
        invalid.polling_rate_hz = Some(1000);
        assert!(preset_operations(&invalid, 0, 0).is_err());
    }
}
