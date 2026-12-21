// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
use super::{
    KeyPerformanceSettings, KeyTargetMode, KeyboardLayout, LightingSettings, RapidTriggerSettings,
    LAYER_COUNT, PROFILE_COUNT,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LayerSettings {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// Last saved lighting operation for this layer. Absence inherits v1–4 profile lighting.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lighting: Option<crate::presets::PresetLighting>,
    /// Retained table when editing a base, or retained base when editing a table.
    /// Editor memory only. Never implicitly include this in a hardware plan.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retained_lighting: Option<crate::presets::PresetLighting>,
    #[serde(
        skip_serializing_if = "BTreeMap::is_empty",
        deserialize_with = "crate::presets::unique_map"
    )]
    pub bindings: crate::mapping::Bindings,
    pub input_latency_ms: u32,
    // Preserve excluded categories without discarding the underlying settings.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub omit_travel: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub omit_latency: bool,
    // These fields retain compatibility with version-1 profile files.
    pub actuation_mm: f32,
    pub deadzone_mm: f32,
    pub rapid_trigger: RapidTriggerSettings,
    pub target_mode: KeyTargetMode,
    pub per_key_editor: KeyPerformanceSettings,
    pub per_key: BTreeMap<String, KeyPerformanceSettings>,
}

impl Default for LayerSettings {
    fn default() -> Self {
        Self {
            name: String::new(),
            lighting: None,
            retained_lighting: None,
            bindings: Default::default(),
            input_latency_ms: 2,
            omit_travel: false,
            omit_latency: false,
            actuation_mm: 1.0,
            deadzone_mm: 3.7,
            rapid_trigger: RapidTriggerSettings::default(),
            target_mode: KeyTargetMode::All,
            per_key_editor: KeyPerformanceSettings::default(),
            per_key: BTreeMap::new(),
        }
    }
}

impl LayerSettings {
    pub fn global_settings(&self) -> KeyPerformanceSettings {
        KeyPerformanceSettings {
            actuation_mm: self.actuation_mm,
            deadzone_mm: self.deadzone_mm,
            rapid_trigger: self.rapid_trigger.clone(),
        }
    }

    pub fn set_global_settings(&mut self, settings: KeyPerformanceSettings) {
        self.actuation_mm = settings.actuation_mm;
        self.deadzone_mm = settings.deadzone_mm;
        self.rapid_trigger = settings.rapid_trigger;
    }

    pub(super) fn normalize(&mut self) {
        if !matches!(self.input_latency_ms, 0 | 2 | 8 | 16) {
            self.input_latency_ms = 2;
        }
        let mut global = self.global_settings();
        global.normalize();
        self.set_global_settings(global);
        self.per_key_editor.normalize();
        for settings in self.per_key.values_mut() {
            settings.normalize();
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProfileSettings {
    pub name: String,
    pub layout: KeyboardLayout,
    pub polling_rate_hz: u32,
    /// Distinguish an intentional v5 rate from a legacy or default display value.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub polling_selected: bool,
    pub selected_layer: usize,
    pub layers: Vec<LayerSettings>,
    pub lighting: LightingSettings,
    /// Only populated for modes the legacy solid/steady table cannot encode.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lighting_effect: Option<crate::presets::PresetLighting>,
}

impl Default for ProfileSettings {
    fn default() -> Self {
        Self::new(0, KeyboardLayout::Iso)
    }
}

impl ProfileSettings {
    pub fn new(index: usize, layout: KeyboardLayout) -> Self {
        Self {
            name: format!("Profile {}", index + 1),
            layout,
            polling_rate_hz: 8_000,
            polling_selected: false,
            selected_layer: 0,
            layers: vec![LayerSettings::default(); LAYER_COUNT],
            lighting: LightingSettings::default(),
            lighting_effect: None,
        }
    }

    pub(super) fn normalize(&mut self, index: usize) {
        if self.name.trim().is_empty() {
            self.name = format!("Profile {}", index + 1);
        }
        if !matches!(self.polling_rate_hz, 2_000 | 4_000 | 8_000) {
            self.polling_rate_hz = 8_000;
            self.polling_selected = false;
        }
        self.selected_layer = self.selected_layer.min(LAYER_COUNT - 1);
        while self.layers.len() < LAYER_COUNT {
            self.layers.push(LayerSettings::default());
        }
        for layer in &mut self.layers {
            layer.normalize();
        }
        self.lighting.normalize();
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DeviceSettings {
    pub selected_profile: usize,
    pub selected_layer: usize,
    pub profiles: Vec<ProfileSettings>,
}

impl Default for DeviceSettings {
    fn default() -> Self {
        Self::new(KeyboardLayout::Iso)
    }
}

impl DeviceSettings {
    pub fn new(layout: KeyboardLayout) -> Self {
        Self {
            selected_profile: 0,
            selected_layer: 0,
            profiles: (0..PROFILE_COUNT)
                .map(|index| ProfileSettings::new(index, layout))
                .collect(),
        }
    }

    pub(super) fn normalize(&mut self) {
        self.selected_profile = self.selected_profile.min(PROFILE_COUNT - 1);
        self.selected_layer = self.selected_layer.min(LAYER_COUNT - 1);
        while self.profiles.len() < PROFILE_COUNT {
            let layout = self
                .profiles
                .first()
                .map_or(KeyboardLayout::Iso, |profile| profile.layout);
            self.profiles
                .push(ProfileSettings::new(self.profiles.len(), layout));
        }
        for (index, profile) in self.profiles.iter_mut().enumerate() {
            profile.normalize(index);
        }
    }

    pub fn profile(&self) -> &ProfileSettings {
        &self.profiles[self.selected_profile]
    }

    pub fn profile_mut(&mut self) -> &mut ProfileSettings {
        &mut self.profiles[self.selected_profile]
    }

    pub fn layer(&self) -> &LayerSettings {
        &self.profile().layers[self.selected_layer]
    }

    pub fn layer_mut(&mut self) -> &mut LayerSettings {
        let layer = self.selected_layer;
        &mut self.profile_mut().layers[layer]
    }
}
