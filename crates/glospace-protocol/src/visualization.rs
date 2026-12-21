// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
use crate::{
    calculate_checksum, GmmkDevice, GmmkError, VISUALIZATION_COMMAND, VISUALIZATION_REPORT_ID,
};
use std::time::{Duration, Instant};

pub(crate) fn parse_visualization_report(response: &[u8]) -> Option<(u8, u8)> {
    if response.len() < 3
        || response[0] != VISUALIZATION_REPORT_ID
        || response[1] != VISUALIZATION_COMMAND
    {
        return None;
    }

    let firmware_value = response[2];
    // CORE clamps the firmware's 0..40 travel value and rounds it to percent.
    let percent = ((u16::from(firmware_value.min(40)) * 100 + 20) / 40) as u8;
    Some((firmware_value, percent))
}

pub(crate) struct VisualizationGuard<'a> {
    device: &'a GmmkDevice,
    armed: bool,
}

impl<'a> VisualizationGuard<'a> {
    pub(crate) fn new(device: &'a GmmkDevice) -> Self {
        Self {
            device,
            armed: true,
        }
    }

    pub(crate) fn disable(mut self) -> Result<(), GmmkError> {
        // An ambiguous disable must never be attempted again by Drop.
        self.armed = false;
        self.device.set_visualization_state(false)
    }
}

impl Drop for VisualizationGuard<'_> {
    fn drop(&mut self) {
        if self.armed {
            // Best-effort recovery if report processing or its callback unwinds.
            let _ = self.device.set_visualization_state(false);
        }
    }
}

impl GmmkDevice {
    fn set_visualization_state(&self, enabled: bool) -> Result<(), GmmkError> {
        let mut payload = [0u8; 64];

        payload[0] = VISUALIZATION_COMMAND;
        payload[1] = if enabled { 1 } else { 0 };
        payload[7] = calculate_checksum(&payload[0..7]);

        self.send_feature(&payload)
    }

    /// Disable visualization as a recovery action without requiring interface 1.
    pub fn disable_visualization(&self) -> Result<(), GmmkError> {
        self.set_visualization_state(false)
    }

    /// Temporarily enable CORE's visualization mode, consume its interface-1
    /// input reports, and always send the disable command before returning.
    pub fn visualize_for<F>(&self, duration: Duration, mut on_sample: F) -> Result<(), GmmkError>
    where
        F: FnMut(u8, u8),
    {
        let visualization_device = self
            .visualization_device
            .as_ref()
            .ok_or(GmmkError::VisualizationInterfaceNotFound)?;

        self.set_visualization_state(true)?;
        let visualization_guard = VisualizationGuard::new(self);

        let stream_result = (|| {
            let deadline = Instant::now() + duration;
            let mut response = [0u8; 64];
            let mut previous_value = None;

            while Instant::now() < deadline {
                let remaining = deadline.saturating_duration_since(Instant::now());
                let timeout_ms = remaining.as_millis().clamp(1, 100) as i32;
                let bytes = visualization_device.read_timeout(&mut response, timeout_ms)?;

                if let Some((firmware_value, percent)) =
                    parse_visualization_report(&response[..bytes])
                {
                    if previous_value != Some(firmware_value) {
                        on_sample(firmware_value, percent);
                        previous_value = Some(firmware_value);
                    }
                }
            }

            Ok(())
        })();

        // CORE disables visualization whenever its UI closes or loses focus.
        // Do the same on both a normal completion and a read error.
        let disable_result = visualization_guard.disable();

        match (stream_result, disable_result) {
            (Err(error), _) => Err(error),
            (Ok(()), Err(error)) => Err(error),
            (Ok(()), Ok(())) => Ok(()),
        }
    }
}
