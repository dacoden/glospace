// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
pub use glospace_protocol::BaseBrightness;
mod config;
mod layout;
mod lighting;
mod performance;
mod profile;

pub use config::{default_config_path, AppConfig, Preferences, PreviewRate, Theme};
pub use layout::KeyboardLayout;
pub use lighting::{KeyTargetMode, LightingChoice, LightingMode, LightingSettings, LightingTarget};
pub use performance::{KeyPerformanceSettings, RapidTriggerSettings};
pub use profile::{DeviceSettings, LayerSettings, ProfileSettings};

pub const CONFIG_VERSION: u32 = 7;
pub const PROFILE_COUNT: usize = 3;
pub const LAYER_COUNT: usize = 3;

// The display of effective values must share the hardware conversions.
pub use glospace_protocol::{
    mm_to_actuation_fw, mm_to_deadzone_fw, mm_to_rapid_trigger_fw, PerKeyLighting,
};
