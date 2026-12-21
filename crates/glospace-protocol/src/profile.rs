// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
use crate::{calculate_checksum, GmmkDevice, GmmkError, REPORT_ID_0};

pub fn validate_profile(profile: u8) -> Result<(), GmmkError> {
    match profile {
        0..=2 => Ok(()),
        _ => Err(GmmkError::InvalidProfile(profile)),
    }
}

pub fn validate_layer(layer: u8) -> Result<(), GmmkError> {
    match layer {
        0..=2 => Ok(()),
        _ => Err(GmmkError::InvalidLayer(layer)),
    }
}

pub fn profile_layer_to_fw_value(profile_index: u8, layer_index: u8) -> Result<u8, GmmkError> {
    validate_profile(profile_index)?;
    validate_layer(layer_index)?;

    Ok(((layer_index & 0x0F) << 4) | (profile_index & 0x0F))
}

impl GmmkDevice {
    /// CORE set-profile command:
    /// byte 0 = 0x05
    /// byte 1 = profile
    /// byte 2 = layer
    /// byte 7 = checksum
    pub fn set_profile(&self, profile_index: u8, layer_index: u8) -> Result<(), GmmkError> {
        validate_profile(profile_index)?;
        validate_layer(layer_index)?;

        let mut payload = [0u8; 64];

        payload[0] = 5;
        payload[1] = profile_index;
        payload[2] = layer_index;
        payload[7] = calculate_checksum(&payload[0..7]);

        self.send_feature(&payload)
    }

    /// CORE profile/layer read request uses command 0x85.
    ///
    /// CORE's native wrapper accepts a 64-byte command buffer plus a separate
    /// report ID. hidapi requires that report ID as an additional first byte,
    /// so the equivalent Linux transfer is 65 bytes.
    pub fn get_profile(&self) -> Result<Vec<u8>, GmmkError> {
        let mut payload = [0u8; 64];

        payload[0] = 133; // 0x85

        payload[7] = calculate_checksum(&payload[0..7]);

        self.send_query(&payload)?;

        let response = self.read_feature(65)?;
        self.journal.capture_selector(&response);
        Ok(response)
    }

    /// Parse CORE's profile/layer response.
    pub fn parse_profile_response(response: &[u8]) -> Result<(u8, u8), GmmkError> {
        if response.len() != 65 {
            return Err(GmmkError::UnexpectedProfileResponse);
        }

        // hidapi returns the HID report ID at byte 0.
        // CORE's native HID wrapper appears to strip it before
        // ParseProfileIndexResponse() sees the data.
        if response[0] != REPORT_ID_0 || response[1] != 133 {
            return Err(GmmkError::UnexpectedProfileResponse);
        }

        let profile = response[2];
        let layer = response[3];

        validate_profile(profile)?;
        validate_layer(layer)?;

        Ok((profile, layer))
    }
}
