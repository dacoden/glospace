// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
//! One base report preserving override tables. No device I/O, authorization
//! token or sender. A matching payload never establishes what is on a board.
use crate::{
    lighting::prepare_solid_lighting_payload, supervised::PassiveReport, GmmkError, VersionEvidence,
};
use std::time::{Duration, Instant};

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

    /// The release evidence ledger has no qualified entry. The endpoint check
    /// already limits the board: the vendor assigns this product ID to the
    /// wired ISO 75% model alone, and the report contains no key index.
    pub fn qualification(self, observed: VersionEvidence) -> SolidQualification {
        SolidQualification {
            operation: self,
            observed,
            missing: match observed {
                VersionEvidence::SupportPackageMatch => &[Gap::Retirement, Gap::StorageRecovery],
                _ => &[Gap::Revision, Gap::Retirement, Gap::StorageRecovery],
            },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gap {
    /// This connection has not reported the reviewed firmware labels.
    Revision,
    /// No [`SaveWindow`] has been observed on a keyboard for this report.
    Retirement,
    /// No reviewed way out of a stop, or accepted statement of the stock risk.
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
            for g in [Gap::Retirement, Gap::StorageRecovery] {
                assert!(q.missing().contains(&g));
            }
        }
    }
}

/// Proof that one submitted save was seen to start, end and stay quiet. Only
/// [`SaveWindow`] creates it. It says nothing about the stored bytes.
#[derive(Debug, PartialEq, Eq)]
pub struct SaveSettled(());

#[must_use]
#[derive(Debug, PartialEq, Eq)]
pub enum SaveDecision {
    Wait(Duration),
    /// Quiet before submission. Nothing has been sent yet.
    Submit,
    Settled(SaveSettled),
    Stop(&'static str),
}

#[derive(Debug, PartialEq, Eq)]
enum Phase {
    Baseline,
    Ready,
    AwaitStart,
    AwaitEnd,
    Settling,
    Closed,
}

/// When may the next command follow one shared Solid? Requires exclusive use,
/// a quiet input before submission, then exactly one start, one end and a
/// quiet margin. The markers carry no identifier, so a second pair, a selector
/// change or any other vendor event ends the attempt.
///
/// The limits only bound waiting. No duration here implies a finished save.
#[derive(Debug)]
pub struct SaveWindow {
    phase: Phase,
    deadline: Instant,
    quiet: Duration,
    /// Just before the transfer. Earlier activity cannot belong to it.
    began: Instant,
}

impl SaveWindow {
    /// Shortest accepted quiet interval on each side. An assumption under
    /// evaluation, not a documented property of the keyboard.
    pub const QUIET: Duration = Duration::from_secs(1);
    pub const START_LIMIT: Duration = Duration::from_secs(2);
    pub const END_LIMIT: Duration = Duration::from_secs(30);

    /// A longer interval can watch for activity after the shortest one.
    pub fn open(now: Instant, quiet: Duration) -> Self {
        let quiet = quiet.max(Self::QUIET);
        Self {
            phase: Phase::Baseline,
            deadline: now + quiet,
            quiet,
            began: now,
        }
    }

    /// Call once with the times just before and after the single transfer.
    pub fn submitted(&mut self, began: Instant, returned: Instant) {
        self.phase = match self.phase {
            Phase::Ready => Phase::AwaitStart,
            _ => Phase::Closed,
        };
        self.began = began;
        self.deadline = returned + Self::START_LIMIT;
    }

    /// `None` is an empty passive read. Only that can end a quiet interval.
    pub fn advance(&mut self, now: Instant, input: Option<PassiveReport>) -> SaveDecision {
        use Phase::*;
        use SaveDecision::*;
        let phase = std::mem::replace(&mut self.phase, Closed);
        if matches!(phase, Ready | Closed) {
            return Stop("Save window is not open");
        }
        let late = now >= self.deadline;
        self.phase = match (phase, input) {
            // Typing and media keys start no save. Never treat them as quiet.
            (phase @ (Baseline | Settling), Some(PassiveReport::OtherReport(_))) => phase,
            (AwaitStart, None | Some(PassiveReport::OtherReport(_))) if late => {
                return Stop("No processing start observed")
            }
            (AwaitEnd, None | Some(PassiveReport::OtherReport(_))) if late => {
                return Stop("No processing end observed")
            }
            (phase, Some(PassiveReport::OtherReport(_))) => phase,
            (Baseline, None) if late => {
                self.phase = Ready;
                return Submit;
            }
            (Settling, None) if late => return Settled(SaveSettled(())),
            (phase, None) => phase,
            (AwaitStart, Some(_)) if now < self.began => {
                return Stop("Keyboard activity just before the report")
            }
            (AwaitStart, Some(PassiveReport::StatusStart)) if !late => {
                self.deadline = now + Self::END_LIMIT;
                AwaitEnd
            }
            (AwaitEnd, Some(PassiveReport::StatusEnd)) if !late => {
                self.deadline = now + self.quiet;
                Settling
            }
            (Baseline, Some(_)) => return Stop("Keyboard activity before submission"),
            _ => return Stop("Unexpected or late keyboard activity during the save"),
        };
        Wait(self.deadline.saturating_duration_since(now))
    }

    /// Read until a decision other than waiting. The reader supplies the time
    /// of each receipt and never sends anything.
    pub(crate) fn run(
        &mut self,
        mut read: impl FnMut() -> Result<(Instant, Option<PassiveReport>), String>,
    ) -> Result<SaveDecision, String> {
        loop {
            let (now, input) = read()?;
            match self.advance(now, input) {
                SaveDecision::Wait(_) => (),
                SaveDecision::Stop(reason) => return Err(reason.into()),
                decision => return Ok(decision),
            }
        }
    }
}

pub(crate) mod session;
pub use session::SolidStep;

#[cfg(test)]
mod faults;
