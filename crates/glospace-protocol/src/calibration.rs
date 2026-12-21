// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
use crate::{calculate_checksum, GmmkDevice, GmmkError};

pub(crate) fn prepare_calibration_payload(stage: u8) -> Result<[u8; 64], GmmkError> {
    if !matches!(stage, 1..=4) {
        return Err(GmmkError::InvalidCalibrationStage(stage));
    }

    let mut payload = [0u8; 64];
    payload[0] = if matches!(stage, 1 | 2) { 28 } else { 30 };
    payload[1] = if matches!(stage, 1 | 3) { 1 } else { 0 };
    payload[7] = calculate_checksum(&payload[0..7]);

    Ok(payload)
}

impl GmmkDevice {
    /// CORE calibration command.
    pub fn calibrate(&self, stage: u8) -> Result<(), GmmkError> {
        // CORE treats stage 1 as the complete 1 -> 2 startup sequence.
        if stage == 1 {
            return self.calibrate_full();
        }

        let payload = prepare_calibration_payload(stage)?;
        self.send_feature(&payload)
    }

    /// CORE's stage-1 calibration sequence is:
    /// stage 1 -> wait 2500ms -> stage 2.
    pub fn calibrate_full(&self) -> Result<(), GmmkError> {
        let stage1 = prepare_calibration_payload(1)?;

        // CORE's stage-1 send resolves after 2500 ms total, rather than
        // adding its normal 550 ms delay to a separate 2500 ms wait.
        self.send_feature_with_delay(&stage1, 2500)?;

        let stage2 = prepare_calibration_payload(2)?;

        self.send_feature(&stage2)?;

        Ok(())
    }
}
