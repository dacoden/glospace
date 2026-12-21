// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
#[cfg(test)]
use crate::model::DeviceSettings;

pub use glospace_core::backend::{
    DeviceDescriptor, DeviceSnapshot, HardwareOperation as CliCommand,
};
pub use glospace_core::firmware::{FirmwareCheckStatus, FirmwareUpdateReport};

#[cfg(not(test))]
pub fn discover_devices() -> Result<Vec<DeviceDescriptor>, String> {
    glospace_core::discover_devices()
}

#[cfg(not(test))]
pub fn run_sequence(device: &DeviceDescriptor, commands: &[CliCommand]) -> Result<String, String> {
    glospace_core::backend::execute_selected(device, commands)
}

#[cfg(not(test))]
pub fn refresh_device(device: &DeviceDescriptor) -> Result<DeviceSnapshot, String> {
    glospace_core::read_device_snapshot(device)
}

#[cfg(test)]
pub fn full_profile_commands(device: &DeviceSettings) -> Result<Vec<CliCommand>, String> {
    glospace_core::full_profile_operations(device)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::KeyboardLayout;

    #[test]
    fn gui_plan_matches_shared_cli_plan_for_every_selection_and_layout() {
        for layout in [KeyboardLayout::Iso, KeyboardLayout::Ansi] {
            let mut settings = DeviceSettings::new(layout);
            for profile in 0..3 {
                for layer in 0..3 {
                    settings.selected_profile = profile;
                    settings.selected_layer = layer;
                    assert_eq!(
                        full_profile_commands(&settings).unwrap(),
                        glospace_core::full_profile_operations(&settings).unwrap()
                    );
                }
            }
        }
    }
}
