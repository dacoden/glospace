// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
use std::sync::atomic::{AtomicBool, Ordering};

static TRACE_REPORTS: AtomicBool = AtomicBool::new(false);

pub fn set_report_logging(enabled: bool) {
    TRACE_REPORTS.store(enabled, Ordering::Relaxed);
}

pub fn calculate_checksum(data: &[u8]) -> u8 {
    let sum: usize = data.iter().map(|&b| b as usize).sum();
    (255 - (sum & 0xFF)) as u8
}

pub(crate) fn log_report(report: &[u8]) {
    log_received("TX", report);
}

pub(crate) fn log_received(direction: &str, report: &[u8]) {
    if TRACE_REPORTS.load(Ordering::Relaxed) {
        eprintln!("{direction} [{} bytes]: {report:02X?}", report.len());
    }
}
