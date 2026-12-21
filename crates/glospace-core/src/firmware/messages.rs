// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
//! Pure message construction at the updater application boundary.
use super::plan::Component;
use serde::Serialize;

pub(super) const BLOCK: usize = 64;
pub(super) const MAX_IMAGE: usize = u16::MAX as usize * BLOCK;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Phase {
    Prepare,
    Data,
    Finalize,
}

// Private application-message constructors; these are NOT HID encoders.
pub(super) fn control(component: Component, phase: Phase, image: &[u8]) -> Vec<u8> {
    let count = (image.len().div_ceil(BLOCK) as u16).to_le_bytes();
    let length = (image.len() as u32).to_le_bytes();
    let sum = image
        .iter()
        .fold(0_u32, |s, &b| s.wrapping_add(b.into()))
        .to_le_bytes();
    match (component, phase) {
        (Component::Led, Phase::Prepare) => [b"\x41".as_slice(), &count].concat(),
        (Component::Led, Phase::Finalize) => [b"\xc1".as_slice(), &sum].concat(),
        (_, Phase::Prepare) => [b"\xba\xc0".as_slice(), &count, &length].concat(),
        (_, Phase::Finalize) => [b"\xba\xc2".as_slice(), &count, &sum, &length].concat(),
        (_, Phase::Data) => unreachable!("Data is an unchanged application slice"),
    }
}
