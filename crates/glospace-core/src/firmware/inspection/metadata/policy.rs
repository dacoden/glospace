// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
//! Compiled verifier policy. Package content, command arguments and environment variables
//! cannot add keys or board profiles. Only this project-owned ASCII artifact has a root.
use super::{Kind, SignedComponent};
use crate::firmware::plan::{Component, ImagePin};

pub(super) const FIXTURE_HASH: &str =
    "782848ea9955d8bdc97ef902053bda143452122de7a4082792dad03a26bf8ce9";

#[derive(Clone, Copy)]
pub(super) struct Root {
    pub issuer: &'static str,
    pub signer: &'static str,
    pub kind: Kind,
    pub publisher: &'static str,
    pub product: &'static str,
    pub public_key: [u8; 32],
    pub valid_from: u64,
    pub valid_until: u64,
    pub revoked: bool,
    pub artifact_pin: Option<&'static str>,
}

pub(super) const ROOTS: &[Root] = &[Root {
    issuer: "GloSpace-fixtures",
    signer: "review-test-1",
    kind: Kind::CompatibilityReview,
    publisher: "Example-Fixtures",
    product: "fixture-board",
    public_key: [
        0xfa, 0x1d, 0x8c, 0xc7, 0x4a, 0x75, 0x86, 0x17, 0x26, 0x1a, 0xb1, 0xc8, 0x38, 0x3a, 0xec,
        0xe1, 0xb7, 0x11, 0x39, 0x05, 0x3b, 0xd6, 0xe7, 0x44, 0x6d, 0xff, 0x37, 0x73, 0x06, 0x05,
        0x29, 0xe1,
    ],
    valid_from: 1704067200,
    valid_until: 4102444800,
    revoked: false,
    artifact_pin: Some(FIXTURE_HASH),
}];

pub(super) const FIXTURE_IMAGES: [(ImagePin, &str); 3] = [
    (
        ImagePin {
            component: Component::Keyboard,
            bytes: 17,
            sha256: "dae40f4bf5d71d60f49d8c66bc87277f7ef525852b7e6674dcb20788abdfabb5",
        },
        "0001",
    ),
    (
        ImagePin {
            component: Component::Radio,
            bytes: 14,
            sha256: "5cf71245944d6106d7aa9bca719b7695b95e0de2c5545570a85544aa865f34c0",
        },
        "0002",
    ),
    (
        ImagePin {
            component: Component::Led,
            bytes: 12,
            sha256: "6ee0a5d9b467965c6a7666ce8baaa1c96c70664a8c86ad2406e98c3fd3ff2015",
        },
        "0003",
    ),
];

/// The supported PCB and loader revisions come from local review, independently
/// of the signer. No exact-board loader assignment exists for the support release.
pub(super) fn board_matches(
    product: &str,
    pcb: &str,
    images: &[SignedComponent; 3],
) -> Option<bool> {
    if product != "fixture-board" {
        return None;
    }
    Some(
        pcb == "rev-A"
            && images
                .iter()
                .zip([
                    ("keyboard-sim", "keyboard-L1"),
                    ("radio-sim", "radio-L1"),
                    ("led-sim", "led-L1"),
                ])
                .all(|(image, (controller, loader))| {
                    image.controller == controller && image.loader == loader
                }),
    )
}
