// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
//! CORE main 4642–4665, 39840–39885. Canonical proposals only.
//! RF can inspect other two-bit fields in each byte. Do not normalize
//! unfamiliar layouts, unused bits or the RT flag into these proposals.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Dks {
    /// RF comparison value, not millimetres.
    pub threshold: u8,
    /// First press, deep press, deep release, final release. 0 skips a bank.
    pub phases: [u8; 4],
}

impl Dks {
    /// Positive hundredths of a millimetre. Keep only the adjustable
    /// interval. CORE rounds half up and sends the zero-based count.
    pub fn new(hundredths: u16, phases: [u8; 4]) -> Option<Self> {
        if !(50..=250).contains(&hundredths) {
            return None;
        }
        let dks = Self {
            threshold: ((hundredths + 5) / 10 - 1) as u8,
            phases,
        };
        dks.valid().then_some(dks)
    }

    fn valid(self) -> bool {
        (4..=24).contains(&self.threshold)
            && self.phases.iter().all(|&phase| phase <= 2)
            && self.phases != [0; 4]
    }

    pub(super) fn encode(self, report: &mut [u8; 64]) -> Option<()> {
        self.valid().then_some(())?;
        report[11] = self.threshold;
        for (i, code) in self.phases.into_iter().enumerate() {
            report[12 + i] = code << (2 * i);
        }
        Some(())
    }

    pub(super) fn decode(report: &[u8; 64]) -> Self {
        Self {
            threshold: report[11],
            phases: std::array::from_fn(|i| report[12 + i] >> (2 * i)),
        }
    }

    /// Qualified travel samples on the non-RT path only. RF 35e2–398e.
    /// Returns at most one new stage per scan. Output flags and release
    /// timing are separate from physical travel state.
    pub fn transition(self, state: &mut Travel, sample: u8, bottom: u8) -> Option<Stage> {
        let (next, stage) = if sample <= self.threshold {
            (Travel::Rest, Stage::Release)
        } else if sample > bottom || sample >= 34 {
            (Travel::Deep, Stage::DeepPress)
        } else {
            match state {
                Travel::Rest => (Travel::Shallow, Stage::Press),
                Travel::Deep => (Travel::Returning, Stage::DeepRelease),
                _ => return None,
            }
        };
        if *state == next {
            return None;
        }
        *state = next;
        Some(stage)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Travel {
    #[default]
    Rest,
    Shallow,
    Deep,
    Returning,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stage {
    Press,
    DeepPress,
    DeepRelease,
    Release,
}

#[cfg(test)]
mod tests {
    use super::{
        super::{Bundle, Mode, Position},
        *,
    };

    #[test]
    fn exact_reports_sparse_order_and_closed_decoder() {
        let p = Position::new(1, 2, 0, 9).unwrap();
        let mode = Mode::Dks(Dks::new(155, [1, 2, 0, 1]).unwrap());
        let bundle = Bundle {
            banks: [[0, 0, 4, 0], [0, 0, 5, 0], [9; 4], [0, 0, 6, 0]],
            mode,
        };
        let reports = bundle.preview(p).unwrap();
        assert_eq!(reports.len(), 4);
        for (r, bank) in reports.iter().zip([0, 1, 3]) {
            assert_eq!(r[..5], [19, 1, 9, 2, bank]);
            assert_eq!(r[8..12], bundle.banks[bank as usize]);
        }
        let a = reports[3];
        assert_eq!(
            a[..16],
            [26, 33, 0, 2, 0, 0, 9, 185, 0, 0, 0, 15, 1, 8, 0, 64]
        );
        assert_eq!(Mode::decode(p, &a), Some(mode));
        for (index, value) in [
            (3, 130),
            (5, 1),
            (9, 2),
            (11, 3),
            (11, 25),
            (12, 3),
            (13, 9),
            (14, 128),
            (15, 192),
            (16, 1),
        ] {
            let mut bad = a;
            bad[index] = value;
            assert_eq!(Mode::decode(p, &bad), None);
        }
        assert!(Mode::decode(p.in_bank(1).unwrap(), &a).is_none());
        for v in 0..=u16::MAX {
            let proposed = Dks::new(v, [1, 0, 0, 0]);
            assert_eq!(proposed.is_some(), (50..=250).contains(&v));
            if let Some(d) = proposed {
                assert_eq!(u16::from(d.threshold) + 1, v / 10 + u16::from(v % 10 >= 5));
            }
        }
        assert!(Dks::new(100, [0; 4]).is_none());
        assert!(Dks::new(100, [1, 2, 3, 1]).is_none());
    }

    #[test]
    fn thresholds_direction_reversals_and_skips() {
        use Stage::*;
        let dks = Dks::new(150, [1; 4]).unwrap();
        let trace = |samples: &[u8], bottom| {
            let mut state = Travel::Rest;
            samples
                .iter()
                .filter_map(|&t| dks.transition(&mut state, t, bottom))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            trace(&[14, 15, 33, 34, 36, 37, 35, 34, 33, 18, 14, 0], 36),
            [Press, DeepPress, DeepRelease, Release]
        );
        assert_eq!(trace(&[38, 0], 36), [DeepPress, Release]);
        assert_eq!(
            trace(&[20, 16, 24, 14, 15, 0], 36),
            [Press, Release, Press, Release]
        );
        assert_eq!(
            trace(&[30, 31, 30, 31, 14], 30),
            [Press, DeepPress, DeepRelease, DeepPress, Release]
        );
        assert_eq!(trace(&[14, 15, 14], 12), [DeepPress, Release]);
    }
}

// Selected RF branches, canonical phase packing and no RT. The fixture
// provides the per-key time gate. No wall-clock or host key-up inferred.
#[cfg(test)]
mod traces {
    use super::*;
    #[derive(Default)]
    struct Scan {
        state: Travel,
        down: [bool; 4],
        pending: [bool; 4],
        release: [bool; 4],
        continuous: [bool; 4],
    }

    impl Scan {
        fn sample(&mut self, dks: Dks, travel: u8, mut ready: bool) -> Vec<(usize, bool)> {
            let mut edges = vec![];
            if let Some(stage) = dks.transition(&mut self.state, travel, 36) {
                // RF 36c2, 384c, 3612 clear different continuous flags.
                match stage {
                    Stage::Press => {}
                    Stage::DeepPress | Stage::Release => {
                        self.continuous[0] = false;
                        self.continuous[2] = false;
                    }
                    Stage::DeepRelease => self.continuous[1] = false,
                }
                let i = stage as usize;
                match dks.phases[i] {
                    1 => self.pending[i] = true,
                    2 if i < 3 => self.continuous[i] = true,
                    _ => {}
                }
            }
            // RF 398e–3ca0. A single event leaves a timed up pending.
            for i in 0..4 {
                let next = if self.pending[i] {
                    if i != 0 && !ready {
                        continue;
                    }
                    self.pending[i] = false;
                    self.release[i] = true;
                    ready = false;
                    true
                } else if self.release[i] {
                    if !ready {
                        continue;
                    }
                    self.release[i] = false;
                    ready = false;
                    false
                } else {
                    // Continuous press can reload the timer, but does
                    // not clear an already open gate (3a14, 3b0a, 3bb0).
                    self.continuous[i]
                };
                if self.down[i] != next {
                    self.down[i] = next;
                    edges.push((i, next));
                }
            }
            edges
        }
    }

    #[test]
    fn gated_single_edges_drain_in_bank_order() {
        let d = Dks::new(100, [1; 4]).unwrap();
        let mut s = Scan::default();
        assert_eq!(s.sample(d, 12, false), [(0, true)]);
        assert!(s.sample(d, 35, false).is_empty());
        assert_eq!(s.sample(d, 20, true), [(0, false)]);
        for i in 1..4 {
            assert_eq!(s.sample(d, 0, true), [(i, true)]);
            assert_eq!(s.sample(d, 0, true), [(i, false)]);
        }
        assert_eq!(s.down, [false; 4]);
    }

    #[test]
    fn neutral_can_still_queue_a_final_pulse_with_a_stale_deep_flag() {
        let d = Dks::new(100, [0, 2, 0, 1]).unwrap();
        let mut s = Scan::default();
        assert_eq!(s.sample(d, 34, true), [(1, true)]);
        assert_eq!(s.sample(d, 0, true), [(3, true)]);
        assert_eq!(s.sample(d, 0, true), [(3, false)]);
        assert_eq!(s.down, [false, true, false, false]);
        // A later deep → intermediate transition clears the stale bit.
        assert!(s.sample(d, 34, true).is_empty());
        assert_eq!(s.sample(d, 33, true), [(1, false)]);
    }

    #[test]
    fn continuous_release_and_skipped_return_are_distinct() {
        let d = Dks::new(100, [2, 2, 2, 0]).unwrap();
        let mut s = Scan::default();
        assert_eq!(s.sample(d, 10, true), [(0, true)]);
        assert_eq!(s.sample(d, 35, true), [(0, false), (1, true)]);
        assert_eq!(s.sample(d, 30, true), [(1, false), (2, true)]);
        assert_eq!(s.sample(d, 0, true), [(2, false)]);
        assert_eq!(s.sample(d, 35, true), [(1, true)]);
        // Direct deep → neutral bypasses 384c. Bit 6 survives the
        // inspected branches. Never assume a release or invent cleanup.
        assert!(s.sample(d, 0, true).is_empty());
        assert!(s.down[1]);
        assert!(s.sample(d, 0, true).is_empty());
    }
}

#[cfg(test)]
mod rapid {
    // RF 14de–14fc, 1596–15a4. Only model the per-switch mode byte.
    fn apply_mode(previous: u8, global: bool, requested: u8) -> u8 {
        if !global || previous & 7 == 0 {
            return requested;
        }
        if previous & 7 == 2 {
            previous | (requested & 0x80)
        } else {
            previous
        }
    }

    #[test]
    fn mode_order_is_observable() {
        let dks = apply_mode(0x80, false, 2);
        let rapid = apply_mode(dks, true, 0x80);
        assert_eq!(rapid, 0x82);
        assert_eq!(apply_mode(rapid, true, 0), 0x82);
        assert_eq!(apply_mode(rapid, false, 0), 0);
        assert_eq!(apply_mode(rapid, false, 2), 2);
        for other in 3..=5 {
            assert_eq!(apply_mode(other, true, 0x80), other);
        }
    }

    // Isolate 32c6–32f0 and 3466–3486, 351c. Inside the intermediate
    // region only, away from threshold, bottom and the 34-count gate.
    fn reverse(state: u8, previous: u8, sample: u8, press: u8, release: u8) -> u8 {
        if sample >= previous && sample - previous >= press && matches!(state, 0x10 | 0x20) {
            state + 1
        } else if sample < previous && previous - sample >= release && matches!(state, 0x11 | 0x21)
        {
            state - 1
        } else {
            state
        }
    }

    #[test]
    fn independent_reversal_deltas_and_equality_on_both_paths() {
        for up in [0x10, 0x20] {
            assert_eq!(reverse(up, 20, 21, 2, 3), up);
            let down = reverse(up, 20, 22, 2, 3);
            assert_eq!(down, up + 1);
            assert_eq!(reverse(down, 22, 20, 2, 3), down);
            assert_eq!(reverse(down, 22, 19, 2, 3), up);
        }
    }
}
