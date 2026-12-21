// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
use crate::{calculate_checksum, GmmkDevice, GmmkError, REPORT_ID_0};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FirmwareVersions {
    pub keyboard: u16,
    pub radio: u16,
    pub led: u16,
}

pub(crate) fn parse_firmware_version_response(
    response: &[u8],
    command: u8,
) -> Result<u16, GmmkError> {
    // hidapi retains report ID 0 at byte 0. CORE's native wrapper strips it,
    // so CORE sees the command and little-endian version at offsets 0 and 1.
    if response.len() < 4 || response[0] != REPORT_ID_0 || response[1] != command {
        return Err(GmmkError::UnexpectedFirmwareResponse);
    }

    Ok(u16::from_le_bytes([response[2], response[3]]))
}

impl GmmkDevice {
    /// Firmware-version query.
    ///
    /// CORE constructs a compact 9-byte command, while its native HID wrapper
    /// supplies the interface's complete Feature-report transfer. With hidapi,
    /// pad that command to the declared 64-byte payload plus report ID.
    pub fn get_firmware_versions(&self) -> Result<FirmwareVersions, GmmkError> {
        let mut versions = [0u16; 3];

        for (index, command) in [240u8, 128u8, 174u8].into_iter().enumerate() {
            let mut payload = [0u8; 64];
            payload[0] = command;
            payload[7] = calculate_checksum(&payload[0..7]);

            self.send_query(&payload)?;

            let response = self.read_feature(65)?;
            versions[index] = parse_firmware_version_response(&response, command)?;
        }

        Ok(FirmwareVersions {
            keyboard: versions[0],
            radio: versions[1],
            led: versions[2],
        })
    }
}
