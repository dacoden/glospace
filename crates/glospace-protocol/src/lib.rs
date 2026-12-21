// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
//! GMMK hardware protocol implementation for GloSpace.

mod actuation;
mod calibration;
mod constants;
mod coordination;
mod distribution;
pub use distribution::MANUAL_CONFIGURATION;
pub const OBSERVATION_ONLY: &str =
    "This alpha supports observation and local editing only. Hardware changes are disabled.";

pub fn require_manual_configuration() -> Result<(), &'static str> {
    MANUAL_CONFIGURATION.then_some(()).ok_or(OBSERVATION_ONLY)
}
mod error;
mod events;
mod firmware;
mod lighting;
pub mod macros;
pub mod mapping;
mod performance;
mod profile;
mod report;
pub mod solid;
mod transaction;
mod transport;
pub use transaction::{transaction_status, Target};
mod visualization;

pub use actuation::{
    mm_to_actuation_fw, mm_to_deadzone_fw, mm_to_rapid_trigger_fw, ActuationConfig,
    RapidTriggerConfig,
};
pub use constants::*;
pub use coordination::{runtime_directory, ProcessLock};
pub use error::GmmkError;
pub use events::{parse_profile_event, supervised, ProfileEvents};
pub use firmware::{FirmwareVersions, VersionEvidence};
pub use lighting::{
    solid_lighting_fields, BaseBrightness, BreathingPreview, BuiltinPreview, PaletteEffect,
    PatternEffect, PatternPreview, PerKeyLighting, ReactiveEffect, ReactivePreview, WaveEffect,
    WavePreview,
};
pub use profile::{profile_layer_to_fw_value, validate_layer, validate_profile};
pub use report::{calculate_checksum, set_report_logging};
pub use transport::{GmmkDevice, SupportedDevice};

pub fn validate_actuation(config: &ActuationConfig) -> Result<(), GmmkError> {
    actuation::prepare_actuation_payload(config).map(|_| ())
}
pub fn validate_polling_rate(rate: u32) -> Result<(), GmmkError> {
    performance::polling_rate_to_fw(rate).map(|_| ())
}
pub fn validate_lighting_keys(keys: &[PerKeyLighting]) -> Result<(), GmmkError> {
    lighting::prepare_per_key_lighting_payloads(keys).map(|_| ())
}

#[cfg(test)]
pub(crate) use actuation::prepare_actuation_payload;
#[cfg(test)]
pub(crate) use calibration::prepare_calibration_payload;
#[cfg(test)]
pub(crate) use firmware::parse_firmware_version_response;
#[cfg(test)]
pub(crate) use lighting::{prepare_per_key_lighting_payloads, prepare_solid_lighting_payload};
#[cfg(test)]
pub(crate) use performance::polling_rate_to_fw;
#[cfg(test)]
pub(crate) use visualization::parse_visualization_report;

#[cfg(test)]
mod tests;
