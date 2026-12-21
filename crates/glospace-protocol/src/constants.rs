// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
// Device identity and report-layout constants.
pub const VENDOR_ID: u16 = 0x342D;
pub const PRODUCT_ID: u16 = 0xE3F0;
pub const TARGET_INTERFACE: i32 = 2;
pub const TARGET_USAGE_PAGE: u16 = 0xFFFF;
pub const TARGET_USAGE: u16 = 0x02;
pub const VISUALIZATION_INTERFACE: i32 = 1;
pub const VISUALIZATION_REPORT_ID: u8 = 0x05;
pub const VISUALIZATION_COMMAND: u8 = 0x1B;
pub const PER_KEY_LIGHTING_SLOT_COUNT: usize = 168;
pub const PER_KEY_COLOR_PAGE_SIZE: usize = 56;
pub const PER_KEY_MODE_PAGE_SIZE: usize = 56;

pub const REPORT_ID_0: u8 = 0x00;
pub const DEFAULT_ACTUATION_DEADZONE_MM: f32 = 3.7;

// CORE uses a 550 ms post-write delay for the wired GMMK 3 PRO HE handler.
// We mirror it during the reverse-engineering/testing phase.
pub const CORE_WRITE_DELAY_MS: u64 = 550;
pub const CORE_READ_DELAY_MS: u64 = 150;
