// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RapidTriggerSettings {
    pub enabled: bool,
    pub press_sensitivity_mm: f32,
    pub release_sensitivity_mm: f32,
}

impl Default for RapidTriggerSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            press_sensitivity_mm: 0.1,
            release_sensitivity_mm: 0.1,
        }
    }
}

impl RapidTriggerSettings {
    pub(super) fn normalize(&mut self) {
        self.press_sensitivity_mm = self.press_sensitivity_mm.clamp(0.1, 1.0);
        self.release_sensitivity_mm = self.release_sensitivity_mm.clamp(0.1, 1.0);
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct KeyPerformanceSettings {
    pub actuation_mm: f32,
    pub deadzone_mm: f32,
    pub rapid_trigger: RapidTriggerSettings,
}

impl Default for KeyPerformanceSettings {
    fn default() -> Self {
        Self {
            actuation_mm: 1.0,
            deadzone_mm: 3.7,
            rapid_trigger: RapidTriggerSettings::default(),
        }
    }
}

impl KeyPerformanceSettings {
    pub(super) fn normalize(&mut self) {
        self.actuation_mm = self.actuation_mm.clamp(0.1, 3.7);
        self.deadzone_mm = self.deadzone_mm.clamp(0.1, 3.7);
        self.rapid_trigger.normalize();
    }
}
