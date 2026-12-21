// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
pub mod supervised;

use crate::{transport::input_device, validate_layer, validate_profile, GmmkDevice, GmmkError};
use hidapi::{HidApi, HidDevice};
use std::time::{Duration, Instant};

/// CORE's HE handler uses [5, 1, profile, layer], optionally prefixed by 6.
/// Notifications are hints: confirm with get_profile before any automatic write.
pub fn parse_profile_event(report: &[u8]) -> Option<(u8, u8)> {
    let report = if report.first() == Some(&6) {
        &report[1..]
    } else {
        report
    };
    if report.len() < 4 || report[..2] != [5, 1] {
        return None;
    }
    validate_profile(report[2]).ok()?;
    validate_layer(report[3]).ok()?;
    Some((report[2], report[3]))
}

pub struct ProfileEvents {
    device: HidDevice,
    pending: Option<(u8, u8)>,
}

impl ProfileEvents {
    /// Passive input handle; does not enable visualization or send any report.
    pub fn open(api: &HidApi, path: &str) -> Result<Self, GmmkError> {
        if !GmmkDevice::supported_devices(api)
            .iter()
            .any(|device| device.path == path)
        {
            return Err(GmmkError::InvalidDevicePath(path.into()));
        }
        let target = api
            .device_list()
            .find(|info| info.path().to_bytes() == path.as_bytes())
            .ok_or(GmmkError::InterfaceNotFound)?;
        let input = input_device(api, target).ok_or(GmmkError::VisualizationInterfaceNotFound)?;
        Ok(Self {
            device: input.open_device(api)?,
            pending: None,
        })
    }

    /// Drain a bounded number of queued reports without blocking or spinning.
    pub fn latest(&mut self) -> Result<Option<(u8, u8)>, GmmkError> {
        let mut latest = self.pending.take();
        let mut report = [0u8; 64];
        for _ in 0..32 {
            let length = self.device.read_timeout(&mut report, 0)?;
            if length == 0 {
                break;
            }
            crate::report::log_received("EVENT", &report[..length]);
            if let Some(event) = parse_profile_event(&report[..length]) {
                latest = Some(event);
            }
        }
        Ok(latest)
    }

    /// Sleep in the HID driver until a useful notification or the maintenance deadline.
    /// Bound unrelated reports so visualization traffic cannot cause a busy loop.
    pub fn wait_for_change(
        &mut self,
        timeout: Duration,
        previous: Option<(u8, u8)>,
    ) -> Result<bool, GmmkError> {
        let start = Instant::now();
        let mut report = [0u8; 64];
        for _ in 0..32 {
            let remaining = timeout.saturating_sub(start.elapsed());
            if remaining.is_zero() {
                break;
            }
            let millis = remaining.as_millis().clamp(1, i32::MAX as u128) as i32;
            let length = self.device.read_timeout(&mut report, millis)?;
            if length == 0 {
                break;
            }
            crate::report::log_received("EVENT", &report[..length]);
            if let Some(pair) = parse_profile_event(&report[..length]) {
                if Some(pair) != previous {
                    self.pending = Some(pair);
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn profile_events_reject_other_reports_and_invalid_indices() {
        assert_eq!(parse_profile_event(&[5, 1, 2, 1]), Some((2, 1)));
        assert_eq!(parse_profile_event(&[6, 5, 1, 0, 2]), Some((0, 2)));
        for report in [&[5, 27, 2, 1][..], &[5, 1, 3, 1], &[5, 1, 1], &[]] {
            assert_eq!(parse_profile_event(report), None);
        }
    }
}
