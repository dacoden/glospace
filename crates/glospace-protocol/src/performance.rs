// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
use crate::{calculate_checksum, validate_profile, GmmkDevice, GmmkError};

pub(crate) fn polling_rate_to_fw(rate_hz: u32) -> Result<u8, GmmkError> {
    // CORE defines values 3-6 for 1000/500/250/125 Hz, but on the tested
    // 342D:E3F0 running KBv103 those values leave the keyboard powered while
    // key reports stop. Keep the CLI on the empirically verified-safe values.
    match rate_hz {
        8000 => Ok(0),
        4000 => Ok(1),
        2000 => Ok(2),
        _ => Err(GmmkError::InvalidPollingRate(rate_hz)),
    }
}

// Keep validation in the pure encoder so tests inspect exactly the payload used
// by the real setter without opening HID. Never encode rejected rates here.
pub(crate) fn prepare_polling_rate_payload(
    profile_index: u8,
    rate_hz: u32,
) -> Result<[u8; 64], GmmkError> {
    validate_profile(profile_index)?;
    let firmware_rate = polling_rate_to_fw(rate_hz)?;

    let mut payload = [0u8; 64];

    payload[0] = 4; // 0x04; CORE's encoder takes profile, not profile/layer nibbles.
    payload[1] = profile_index;
    payload[2] = firmware_rate;

    payload[7] = calculate_checksum(&payload[0..7]);
    Ok(payload)
}

impl GmmkDevice {
    pub fn set_polling_rate(&self, profile_index: u8, rate_hz: u32) -> Result<(), GmmkError> {
        let payload = prepare_polling_rate_payload(profile_index, rate_hz)?;
        self.send_feature(&payload)
    }

    pub fn set_input_latency(&self, latency_ms: u32) -> Result<(), GmmkError> {
        if !matches!(latency_ms, 0 | 2 | 8 | 16) {
            return Err(GmmkError::InvalidInputLatency(latency_ms));
        }

        let debounce_fw = (latency_ms as f32 / 5.0).round() as u8;

        let mut payload = [0u8; 64];

        payload[0] = 17; // 0x11
        payload[2] = debounce_fw;

        payload[7] = calculate_checksum(&payload[0..7]);

        self.send_feature(&payload)
    }
}

#[cfg(test)]
mod polling_tests {
    use super::*;

    #[test]
    fn allowed_polling_payloads_preserve_core_fields_checksum_and_padding() {
        for profile in 0..=2 {
            for (rate, firmware, profile_zero_checksum) in
                [(8000, 0, 0xfb_u8), (4000, 1, 0xfa), (2000, 2, 0xf9)]
            {
                let payload = prepare_polling_rate_payload(profile, rate).unwrap();
                assert_eq!(
                    &payload[..8],
                    &[
                        4,
                        profile,
                        firmware,
                        0,
                        0,
                        0,
                        0,
                        profile_zero_checksum - profile
                    ]
                );
                assert!(payload[8..].iter().all(|byte| *byte == 0));
            }
        }
    }

    #[test]
    fn rejected_rates_and_profiles_never_produce_a_payload() {
        for profile in 0..=2 {
            for rate in [0, 125, 250, 500, 1000, 7999, u32::MAX] {
                assert!(matches!(prepare_polling_rate_payload(profile, rate),
                    Err(GmmkError::InvalidPollingRate(rejected)) if rejected == rate));
            }
        }
        for profile in [3, 0x10, u8::MAX] {
            assert!(matches!(prepare_polling_rate_payload(profile, 8000),
                Err(GmmkError::InvalidProfile(rejected)) if rejected == profile));
        }
    }
}
