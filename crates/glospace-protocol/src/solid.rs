// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
//! One base report preserving override tables. No device I/O, authorization
//! token or sender. A matching payload never establishes what is on a board.
use crate::{lighting::prepare_solid_lighting_payload, GmmkError, VersionEvidence};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SharedSolid([u8; 64]);

impl SharedSolid {
    /// Input is the stored CORE percentage, after any UI gain conversion.
    pub fn new(rgb: [u8; 3], brightness: u8) -> Result<Self, GmmkError> {
        let [r, g, b] = rgb;
        prepare_solid_lighting_payload(7, r, g, b, brightness).map(Self)
    }

    pub fn payload(&self) -> &[u8; 64] {
        &self.0
    }

    /// The release evidence ledger has no qualified entry. A future entry
    /// must cover the board (or an equivalent family), not just version labels.
    pub fn qualification(self, observed: VersionEvidence) -> SolidQualification {
        SolidQualification {
            operation: self,
            observed,
            missing: match observed {
                VersionEvidence::SupportPackageMatch => {
                    &[Gap::Variant, Gap::Retirement, Gap::StorageRecovery]
                }
                _ => &[
                    Gap::Revision,
                    Gap::Variant,
                    Gap::Retirement,
                    Gap::StorageRecovery,
                ],
            },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gap {
    Revision,
    Variant,
    Retirement,
    StorageRecovery,
}

/// Diagnostic only. No constructor from saved configuration or user flags.
/// The distribution policy and the user's decision remain separate checks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SolidQualification {
    operation: SharedSolid,
    observed: VersionEvidence,
    missing: &'static [Gap],
}

impl SolidQualification {
    pub fn operation(&self) -> SharedSolid {
        self.operation
    }

    pub fn observed(&self) -> VersionEvidence {
        self.observed
    }

    pub fn missing(&self) -> &[Gap] {
        self.missing
    }

    pub fn eligible(&self) -> bool {
        self.missing.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BaseBrightness, FirmwareVersions};

    #[test]
    fn exact_keybed_payload_and_gain_are_preserved() {
        let solid = SharedSolid::new([0x12, 0x34, 0xff], 40).unwrap();
        let mut expected = [0; 64];
        expected[..9].copy_from_slice(&[7, 7, 10, 8, 9, 0x12, 0x34, 0xff, 0x91]);
        assert_eq!(solid.payload(), &expected);
        assert!(SharedSolid::new([1, 2, 3], 101).is_err());
        for percent in 0..=100 {
            for b in [
                BaseBrightness::from_core(percent),
                BaseBrightness::from_gain(percent),
            ] {
                let b = b.unwrap();
                let solid = SharedSolid::new([255; 3], b.core_percent()).unwrap();
                let p = solid.payload();
                assert_eq!(&p[..8], &[7, 7, 10, b.level(), 9, 255, 255, 255]);
                assert_eq!(p[..9].iter().copied().fold(0u8, u8::wrapping_add), 255);
                assert!(p[9..].iter().all(|&b| b == 0));
            }
        }
    }

    #[test]
    fn no_revision_authorizes_a_writer() {
        use VersionEvidence::*;
        let solid = SharedSolid::new([1, 2, 3], 40).unwrap();
        for observation in [
            Unobserved,
            Incomplete,
            Inconsistent,
            Earlier,
            SupportPackageMatch,
            Other(FirmwareVersions {
                keyboard: 0x104,
                radio: 0x200,
                led: 0x101,
            }),
        ] {
            let q = solid.qualification(observation);
            assert!(!q.eligible());
            assert_eq!(
                q.missing().contains(&Gap::Revision),
                observation != SupportPackageMatch
            );
            for g in [Gap::Variant, Gap::Retirement, Gap::StorageRecovery] {
                assert!(q.missing().contains(&g));
            }
        }
    }
}

/// Replay previously classified evidence. Ordering is host observation order.
/// An apparently clean pair could still be queued traffic from a different
/// operation. There is deliberately no "ready" outcome.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ProcessingTrace {
    #[default]
    BeforeSubmission,
    AwaitingStart,
    AwaitingEnd,
    PairObserved,
    ConflictingTraffic,
}

impl ProcessingTrace {
    pub fn submitted(&mut self) {
        *self = match self {
            Self::BeforeSubmission => Self::AwaitingStart,
            _ => Self::ConflictingTraffic,
        };
    }

    pub fn observe(&mut self, report: crate::supervised::PassiveReport) {
        use crate::supervised::PassiveReport::{StatusEnd, StatusStart};
        *self = match (*self, report) {
            (Self::AwaitingStart, StatusStart) => Self::AwaitingEnd,
            (Self::AwaitingEnd, StatusEnd) => Self::PairObserved,
            _ => Self::ConflictingTraffic,
        };
    }

    pub fn unresolved(self) -> &'static str {
        match self {
            Self::BeforeSubmission => "No host submission recorded",
            Self::AwaitingStart => "No processing start observed",
            Self::AwaitingEnd => "No processing end observed",
            Self::PairObserved => "Processing pair observed. Attribution and retirement unproven",
            Self::ConflictingTraffic => "Unexpected or out-of-order traffic",
        }
    }
}

#[cfg(test)]
mod faults;
