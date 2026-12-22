// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
//! Passive-only guard for supervised wired profile switches.
//! No HID access, context confirmation or authorization is performed here.

use super::parse_profile_event;
use std::io::{self, Write};
use std::time::{Duration, Instant};

/// Safe to journal with receipt time and length. Never retain keyboard bitmaps,
/// shortcut key codes, visualization samples or arbitrary vendor payloads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PassiveReport {
    Profile(u8, u8),
    InvalidProfile,
    StatusStart,
    StatusEnd,
    InvalidStatus,
    OtherVendor(u8),
    OtherReport(Option<u8>),
}

impl PassiveReport {
    /// Record even rejected reports before evaluating the transition. The caller
    /// syncs the private journal and stops on any logging or sync failure.
    pub fn record(
        log: &mut impl Write,
        elapsed: Duration,
        number: usize,
        raw: &[u8],
    ) -> io::Result<Self> {
        let kind = Self::classify(raw);
        writeln!(
            log,
            "PASSIVE t_us={} number={number} len={} kind={kind:?}",
            elapsed.as_micros(),
            raw.len()
        )?;
        Ok(kind)
    }

    pub(crate) fn classify(raw: &[u8]) -> Self {
        match raw {
            [5, 1, _, _] | [6, 5, 1, _, _] => match parse_profile_event(raw) {
                Some((p, l)) => Self::Profile(p, l),
                None => Self::InvalidProfile,
            },
            [5, 1, ..] => Self::InvalidProfile,
            [5, 15, 1, 0] => Self::StatusStart,
            [5, 15, 0, 0] => Self::StatusEnd,
            [5, 15, ..] => Self::InvalidStatus,
            [5, subtype, ..] => Self::OtherVendor(*subtype),
            _ => Self::OtherReport(raw.first().copied()),
        }
    }
}

#[must_use]
#[derive(Debug, PartialEq, Eq)]
pub enum SwitchDecision {
    Wait(Duration),
    /// Passive traffic settled. The two independent active samples are still required.
    Quiet,
    Stop(&'static str),
}

#[derive(Debug)]
enum Phase {
    AwaitProfile((u8, u8)),
    AfterProfile,
    AwaitStatusEnd,
    AfterStatus,
    Closed,
}

/// Use once, starting at the operator cue, after checking for queued reports.
/// Reject all traffic outside this window. The caller retains the session,
/// identity, lock, input budget and total deadlines. I/O errors always abort.
pub struct ProfileSwitch {
    phase: Phase,
    deadline: Instant,
}

impl ProfileSwitch {
    const SETTLE: Duration = Duration::from_secs(1);

    pub fn at_cue(expected: (u8, u8), cue: Instant) -> Self {
        Self {
            phase: Phase::AwaitProfile(expected),
            deadline: cue + Duration::from_secs(10),
        }
    }

    /// Pass each report separately with its host receipt time. None means a
    /// passive read timed out. Only an empty read may finish a quiet interval.
    pub fn advance(&mut self, now: Instant, input: Option<PassiveReport>) -> SwitchDecision {
        use Phase::*;
        use SwitchDecision::*;
        let phase = std::mem::replace(&mut self.phase, Closed);
        if matches!(phase, Closed) {
            return Stop("Switch window already closed");
        }
        if now >= self.deadline {
            return match (phase, input) {
                (AwaitProfile(_), _) => Stop("Missing or late profile notification"),
                (AwaitStatusEnd, _) => Stop("Incomplete switch status pair"),
                (_, Some(_)) => Stop("Passive report at or after quiet deadline"),
                (_, None) => Quiet,
            };
        }
        self.phase = match (phase, input) {
            (state, None) => state,
            (AwaitProfile(expected), Some(PassiveReport::Profile(p, l))) if expected == (p, l) => {
                self.deadline = now + Self::SETTLE;
                AfterProfile
            }
            // Both status edges must fit the original settle interval. Only
            // the completed pair starts a new uninterrupted second of quiet.
            (AfterProfile, Some(PassiveReport::StatusStart)) => AwaitStatusEnd,
            (AwaitStatusEnd, Some(PassiveReport::StatusEnd)) => {
                self.deadline = now + Self::SETTLE;
                AfterStatus
            }
            (_, Some(PassiveReport::Profile(..))) => {
                return Stop("Wrong or repeated profile notification")
            }
            (_, Some(PassiveReport::StatusStart | PassiveReport::StatusEnd)) => {
                return Stop("Unexpected switch status order")
            }
            _ => return Stop("Unrecognized passive HID report"),
        };
        Wait(self.deadline.duration_since(now))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use SwitchDecision::*;

    const CHANGE: &[u8] = &[5, 1, 1, 0];
    const START: &[u8] = &[5, 15, 1, 0];
    const END: &[u8] = &[5, 15, 0, 0];

    fn event(raw: &[u8]) -> Option<PassiveReport> {
        Some(PassiveReport::classify(raw))
    }

    #[test]
    fn e1_receipt_spacing_with_candidate_followup_requires_complete_pair_and_quiet() {
        let cue = Instant::now();
        let change = cue + Duration::from_micros(2_676_445);
        let followup = change + Duration::from_micros(111_617);
        let mut switch = ProfileSwitch::at_cue((1, 0), cue);
        assert_eq!(
            switch.advance(change, event(CHANGE)),
            Wait(Duration::from_secs(1))
        );
        // Synthetic status bytes. Only the length, timing and failed profile
        // parse of the second report survived the original E1 journal.
        assert_eq!(parse_profile_event(START), None);
        assert_eq!(
            switch.advance(followup, event(START)),
            Wait(Duration::from_micros(888_383))
        );
        let end = followup + Duration::from_millis(50);
        assert_eq!(
            switch.advance(end, event(END)),
            Wait(Duration::from_secs(1))
        );
        assert!(matches!(
            switch.advance(change + Duration::from_secs(1), None),
            Wait(_)
        ));
        assert_eq!(switch.advance(end + Duration::from_secs(1), None), Quiet);
        assert!(matches!(switch.advance(end, None), Stop(_)));
    }

    #[test]
    fn original_profile_only_and_prefixed_paths_still_require_quiet() {
        let t = Instant::now();
        for change in [&[5, 1, 0, 0][..], &[6, 5, 1, 0, 0]] {
            let mut s = ProfileSwitch::at_cue((0, 0), t);
            assert_eq!(s.advance(t, None), Wait(Duration::from_secs(10)));
            assert_eq!(s.advance(t, event(change)), Wait(Duration::from_secs(1)));
            assert_eq!(s.advance(t + Duration::from_secs(1), None), Quiet);
        }
    }

    #[test]
    fn e2_layer_cues_require_the_exact_layer_and_unchanged_profile() {
        // Synthetic only. A knob advance wraps after L3. A reverse chord
        // would instead go directly from L2 to L1. Neither permits P2/L1.
        let t = Instant::now();
        for layer in [1, 2, 0] {
            let expected = (0, layer);
            for p in 0..3 {
                for l in 0..3 {
                    if (p, l) != expected {
                        let mut guard = ProfileSwitch::at_cue(expected, t);
                        assert!(matches!(guard.advance(t, event(&[5, 1, p, l])), Stop(_)));
                    }
                }
            }
            let mut guard = ProfileSwitch::at_cue(expected, t);
            let after = |ms| t + Duration::from_millis(ms);
            let change = [5, 1, 0, layer];
            assert_eq!(
                guard.advance(t, event(&change)),
                Wait(Duration::from_secs(1))
            );
            assert!(matches!(guard.advance(after(100), event(START)), Wait(_)));
            assert!(matches!(guard.advance(after(300), event(END)), Wait(_)));
            assert!(matches!(guard.advance(after(1000), None), Wait(_)));
            assert_eq!(guard.advance(after(1300), None), Quiet);
        }
    }

    #[test]
    fn e2_consumer_input_before_layer_event_is_redacted_and_terminal() {
        // Only ID, length and receipt time survived. These usage bytes are
        // synthetic candidates, including a release during output cleanup.
        let cue = Instant::now();
        let receipt = cue + Duration::from_micros(2_268_906);
        for usage in [0xe2, 0xe9, 0xea, 0] {
            let mut log = Vec::new();
            let kind = PassiveReport::record(
                &mut log,
                Duration::from_micros(30_150_578),
                4,
                &[3, usage, 0],
            )
            .unwrap();
            assert_eq!(kind, PassiveReport::OtherReport(Some(3)));
            assert_eq!(
                log,
                b"PASSIVE t_us=30150578 number=4 len=3 kind=OtherReport(Some(3))\n"
            );
            let mut guard = ProfileSwitch::at_cue((0, 2), cue);
            assert_eq!(
                guard.advance(receipt, Some(kind)),
                Stop("Unrecognized passive HID report")
            );
            assert_eq!(
                guard.advance(receipt + Duration::from_millis(1), event(&[5, 1, 0, 2])),
                Stop("Switch window already closed")
            );
        }
    }

    #[test]
    fn never_skip_unexpected_traffic_or_recover_from_a_stop() {
        let t = Instant::now();
        let traces: &[&[&[u8]]] = &[
            &[START],
            &[END],
            &[&[5, 1, 0, 0]],
            &[&[5, 1, 1, 1]],
            &[CHANGE, CHANGE],
            &[CHANGE, END],
            &[CHANGE, START, START],
            &[CHANGE, START, CHANGE],
            &[CHANGE, START, END, START],
            &[CHANGE, START, END, END],
            &[CHANGE, &[5, 15, 1, 1]],
            &[CHANGE, &[5, 15, 2, 0]],
            &[CHANGE, &[6, 5, 15, 1, 0]],
            &[CHANGE, &[5, 1, 1]],
            &[CHANGE, &[5, 1, 1, 0, 0]],
            &[CHANGE, &[5, 1, 3, 0]],
            &[CHANGE, &[5, 1, 1, 3]],
            &[CHANGE, &[5, 27, 1, 0]],
            &[CHANGE, &[5, 208, 1, 0]],
            &[CHANGE, &[5, 0xff, 0, 0]],
            &[CHANGE, &[1; 16]],
            &[CHANGE, &[]],
        ];
        for trace in traces {
            let mut s = ProfileSwitch::at_cue((1, 0), t);
            let (last, prefix) = trace.split_last().unwrap();
            for report in prefix {
                assert!(matches!(s.advance(t, event(report)), Wait(_)));
            }
            assert!(matches!(s.advance(t, event(last)), Stop(_)), "{trace:?}");
            assert!(matches!(s.advance(t, event(CHANGE)), Stop(_)));
        }
    }

    #[test]
    fn deadline_cannot_be_extended_by_late_or_incomplete_traffic() {
        let t = Instant::now();
        for report in [None, event(CHANGE)] {
            let mut s = ProfileSwitch::at_cue((1, 0), t);
            assert!(matches!(
                s.advance(t + Duration::from_secs(10), report),
                Stop(_)
            ));
        }
        for report in [None, event(END)] {
            let mut s = ProfileSwitch::at_cue((1, 0), t);
            assert!(matches!(s.advance(t, event(CHANGE)), Wait(_)));
            assert!(matches!(
                s.advance(t + Duration::from_millis(999), event(START)),
                Wait(_)
            ));
            assert!(matches!(
                s.advance(t + Duration::from_secs(1), report),
                Stop(_)
            ));
        }
    }

    #[test]
    fn journal_discriminates_vendor_subtypes_without_recording_user_input() {
        use PassiveReport::*;
        let mut log = Vec::new();
        let kind =
            PassiveReport::record(&mut log, Duration::from_micros(3549631), 2, &[5, 208, 7, 0])
                .unwrap();
        assert_eq!(kind, OtherVendor(208));
        assert_eq!(
            log,
            b"PASSIVE t_us=3549631 number=2 len=4 kind=OtherVendor(208)\n"
        );
        assert!(PassiveReport::record(&mut &mut [0u8; 2][..], Duration::ZERO, 1, CHANGE).is_err());
        assert_eq!(PassiveReport::classify(&[5, 15, 3, 4]), InvalidStatus);
        assert_eq!(PassiveReport::classify(&[1; 16]), OtherReport(Some(1)));
        assert_eq!(PassiveReport::classify(&[5, 1, 9, 0]), InvalidProfile);
    }
}
