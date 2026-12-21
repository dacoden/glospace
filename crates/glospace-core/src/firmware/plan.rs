// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
//! In-memory image validation. The caller owns the provenance of the expected digests.
use super::artifacts::copy_and_digest;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Component {
    Keyboard,
    Radio,
    Led,
}

pub(super) const COMPONENT_ORDER: [Component; 3] =
    [Component::Keyboard, Component::Radio, Component::Led];

/// A role-bound content fingerprint. Trust in its source is a separate policy.
#[derive(Clone, Copy)]
pub(super) struct ImagePin {
    pub component: Component,
    pub bytes: usize,
    pub sha256: &'static str,
}

impl ImagePin {
    pub(super) fn matches(&self, role: Component, bytes: usize, sha256: &str) -> bool {
        self.component == role
            && self.bytes == bytes
            && valid_image_length(bytes)
            && self.sha256 == sha256
    }
}

fn valid_image_length(bytes: usize) -> bool {
    (1..=super::messages::MAX_IMAGE).contains(&bytes)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Identity {
    pub(super) product: &'static str,
    pub(super) board_revision: Option<&'static str>,
    pub(super) bootloader: Option<&'static str>,
}

pub(super) struct Image {
    pub(super) component: Component,
    pub(super) bytes: Vec<u8>,
    pub(super) expected_sha256: String,
    pub(super) expected_version: u16,
    pub(super) identity: Identity,
}

pub(super) fn digest(data: &[u8]) -> String {
    // An in-memory slice and sink cannot fail at this exact bound.
    copy_and_digest(data, std::io::sink(), data.len() as u64)
        .unwrap()
        .1
}

pub(super) fn preflight(identity: &Identity, images: &[Image]) -> Result<(), &'static str> {
    if identity.board_revision.is_none() || identity.bootloader.is_none() {
        return Err("Unknown board/bootloader identity; model or VID:PID alone is insufficient");
    }
    if images.len() != 3 {
        return Err("Incomplete component set");
    }
    for (image, component) in images.iter().zip(COMPONENT_ORDER) {
        if image.component != component || &image.identity != identity {
            return Err("Component order or exact fixture identity mismatch");
        }
        if !valid_image_length(image.bytes.len()) || digest(&image.bytes) != image.expected_sha256 {
            return Err(
                "Empty, oversized or corrupted image; reject the entire plan before transfer",
            );
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn release_pin_rejects_substituted_component_and_rehashed_replacement() {
        // SHA-256 of the project-owned test input "abc".
        let pin = ImagePin {
            component: Component::Radio,
            bytes: 3,
            sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
        };
        assert!(pin.matches(Component::Radio, 3, &digest(b"abc")));
        assert!(!pin.matches(Component::Keyboard, 3, &digest(b"abc")));
        assert!(!pin.matches(Component::Radio, 3, &digest(b"abd")));
        assert!(!pin.matches(Component::Radio, 2, pin.sha256));
    }
}
