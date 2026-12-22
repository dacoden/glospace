// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
use thiserror::Error;

#[derive(Error, Debug)]
pub enum GmmkError {
    #[error("Device is busy in another GloSpace operation; retry when it finishes")]
    DeviceBusy,

    #[error("Unable to coordinate hardware access: {0}")]
    Coordination(String),

    #[error("Invalid physical actuation key ID {0} (supported: 0-167)")]
    InvalidActuationKey(u8),

    #[error("HID API error: {0}")]
    Hid(#[from] hidapi::HidError),

    #[error("GMMK 3 PRO HE HID write endpoint not found")]
    InterfaceNotFound,

    #[error("Ambiguous keyboard identity or path. Select one unique keyboard.")]
    AmbiguousDevice,

    #[error("Invalid or unavailable HID device path {0}")]
    InvalidDevicePath(String),

    #[error("Unexpected profile response")]
    UnexpectedProfileResponse,

    #[error("Unexpected firmware response")]
    UnexpectedFirmwareResponse,

    #[error("Invalid profile {0}; supported profiles are 0, 1, 2")]
    InvalidProfile(u8),

    #[error("Invalid layer {0}; supported layers are 0, 1, 2")]
    InvalidLayer(u8),

    #[error("Actuation point {0}mm out of valid range (0.1mm - 3.7mm)")]
    InvalidActuation(f32),

    #[error("Rapid Trigger sensitivity {0}mm out of valid range (0.1mm - 1.0mm)")]
    InvalidRapidTrigger(f32),

    #[error("Deadzone {0}mm out of valid range (0.1mm - 3.7mm)")]
    InvalidDeadzone(f32),

    #[error(
        "Polling rate {0}Hz is not safe on this device/firmware (verified working: 2000, 4000, 8000)"
    )]
    InvalidPollingRate(u32),

    #[error("Invalid input latency {0}ms (supported: 0, 2, 8, 16)")]
    InvalidInputLatency(u32),

    #[error("Invalid lighting brightness {0}% (supported: 0-100)")]
    InvalidLightingBrightness(u8),

    #[error("Invalid lighting speed {0}% (supported: 0-100)")]
    InvalidLightingSpeed(u8),
    #[error("This effect requires speed in the CORE editor range of 1–100%")]
    InvalidEffectRate,

    #[error("No keys were selected for per-key lighting")]
    EmptyPerKeyLightingSelection,

    #[error("Invalid physical lighting key ID {0} (supported: 0-167)")]
    InvalidLightingKey(u8),

    #[error("Invalid calibration stage {0} (supported stages: 1, 2, 3, 4)")]
    InvalidCalibrationStage(u8),

    #[error("HID report is too large: {0} bytes")]
    ReportTooLarge(usize),

    #[error("The keyboard's input interface (interface 1) was not found, or access to it is not permitted")]
    VisualizationInterfaceNotFound,
}
