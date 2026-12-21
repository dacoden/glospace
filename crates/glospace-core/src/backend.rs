// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
pub(crate) mod discovery;
mod execution;
mod plan;
mod types;

pub use discovery::{
    discover_devices, format_firmware_versions, read_active_profile, read_firmware,
    read_firmware_versions, selected_profile,
};
#[cfg(feature = "firmware-check")]
pub use discovery::{read_device_snapshot, read_hardware_snapshot};
pub(crate) use execution::execute_sequence_on_device;
pub use execution::{
    execute_full_profile, execute_operation, execute_selected, execute_sequence, REPLAY_DISABLED,
};
pub use plan::{full_profile_operations, lighting_operations, lighting_state_operations};
pub use types::{DeviceDescriptor, DeviceSnapshot, HardwareOperation};

#[cfg(test)]
mod tests;
