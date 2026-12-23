// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
pub mod backend;
pub mod firmware;
pub mod keymap;
pub mod macros;
pub mod mapping;
pub mod model;
pub mod monitor;
pub mod planner;
pub mod presets;
pub mod shared_solid;
pub use glospace_protocol::{
    recovery, set_report_logging, shared_solid_enabled, standing, ProcessLock, Standing, Stop,
    MANUAL_CONFIGURATION, OBSERVATION_ONLY, SHARED_SOLID,
};

#[cfg(feature = "firmware-check")]
pub use backend::read_device_snapshot;
pub use backend::{
    discover_devices, execute_operation, execute_sequence, format_firmware_versions,
    full_profile_operations, read_active_profile, read_firmware, read_firmware_versions,
    DeviceDescriptor, DeviceSnapshot, HardwareOperation,
};
#[cfg(feature = "firmware-check")]
pub use firmware::check_firmware_updates;
pub use firmware::{
    FirmwareCheckStatus, FirmwareComponentStatus, FirmwareUpdateReport,
    GLORIOUS_FIRMWARE_MANIFEST_URL,
};
