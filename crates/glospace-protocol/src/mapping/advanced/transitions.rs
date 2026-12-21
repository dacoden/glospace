// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
//! Selected RF scan branches in isolation. Input here is already qualified
//! travel, not raw sensor samples or wall time. No OS event generation.
//! Assumes clear output gates and no intervening mode/context changes.
use super::Mode;

#[derive(Default, Debug, Eq, PartialEq, Clone, Copy)]
enum State {
    #[default]
    Idle,
    Pending,
    Short,
    Held,
    Released,
}

#[derive(Default)]
struct Scan {
    state: State,
    level: u8,
    down: Option<u8>, // bank
    pulse: bool,
    repeat_interval: Option<u16>,
}

impl Scan {
    fn sample(&mut self, mode: Mode, level: u8, elapsed_ticks: u16) {
        use State::*;
        let rising = level.saturating_sub(self.level) > 2;
        let falling = self.level.saturating_sub(level) > 2;
        let tap = matches!(mode, Mode::ModTap { .. });
        if level == 0 {
            // RF 3cbc, 3e68, 3fce. Short toggle survives neutral.
            self.level = 0;
            if self.state == Short && !tap {
                if mode == Mode::Retrigger
                    && self.repeat_interval.is_some_and(|t| elapsed_ticks >= t)
                {
                    // One expiry of the separate repeat countdown at 3fe6.
                    self.repeat_interval = None;
                    self.pulse = !self.pulse;
                    self.down = self.pulse.then_some(0);
                }
            } else {
                *self = Self::default();
            }
            return;
        }
        // 3d1c tests pending time before the return-travel branch. Toggle's
        // threshold at 3f56/411e is on the non-descending path.
        match self.state {
            Idle => self.state = Pending,
            Pending
                if (tap || level >= self.level) && elapsed_ticks >= mode.hold_ticks().unwrap() =>
            {
                self.state = Held;
                self.down = Some(0);
                self.level = level;
            }
            Pending if falling => {
                self.state = Short;
                self.down = Some(u8::from(tap));
            }
            Held if falling => {
                self.state = Released;
                self.down = None;
            }
            Short if !tap && rising => {
                self.state = Released;
                self.down = None;
            }
            _ => {}
        }
        if rising || falling {
            self.level = level;
        }
    }
}

#[test]
fn pending_timeout_is_inclusive_and_short_release_uses_bank_one() {
    let mode = Mode::mod_tap(201).unwrap();
    for ticks in [104, 105, 106] {
        let mut key = Scan::default();
        for _ in 0..2 {
            key.sample(mode, 9, 0);
            key.sample(mode, 9, ticks);
            if ticks < 105 {
                assert_eq!(key.down, None);
                key.sample(mode, 7, ticks);
                assert_eq!(key.down, None);
                key.sample(mode, 6, ticks);
                assert_eq!(key.down, Some(1));
            } else {
                assert_eq!(key.down, Some(0));
            }
            key.sample(mode, 0, 0);
            assert_eq!(key.down, None);
        }
    }
    let mut abrupt = Scan::default();
    abrupt.sample(mode, 9, 0);
    abrupt.sample(mode, 0, 10);
    assert_eq!(abrupt.down, None);
}

#[test]
fn short_latch_second_press_and_retrigger_are_distinct_from_long_hold() {
    for mode in [Mode::Hold, Mode::Retrigger] {
        let mut short = Scan::default();
        short.sample(mode, 9, 0);
        short.sample(mode, 5, 50);
        short.sample(mode, 0, 0);
        assert_eq!(short.down, Some(0));
        // Inject timer intervals, without assuming a measured pulse rate.
        short.repeat_interval = Some(2);
        short.sample(mode, 0, 2);
        if mode == Mode::Retrigger {
            short.repeat_interval = Some(17);
            short.sample(mode, 0, 18);
            assert_eq!(short.down, None);
        } else {
            assert_eq!(short.down, Some(0));
        }
        short.sample(mode, 9, 0);
        assert_eq!(short.down, None);
        let mut long = Scan::default();
        long.sample(mode, 9, 0);
        long.sample(mode, 9, 99);
        assert_eq!(long.down, None);
        long.sample(mode, 9, 100);
        assert_eq!(long.down, Some(0));
        long.sample(mode, 0, 0);
        assert_eq!(long.down, None);
    }
}

#[test]
fn separate_key_counters_do_not_share_latch() {
    // Independent per-position state only. The shared USB output bitmap
    // and interactions between two equal logical usages are not modeled.
    let mut keys = [Scan::default(), Scan::default()];
    for key in &mut keys {
        key.sample(Mode::Hold, 9, 0);
        key.sample(Mode::Hold, 6, 12);
        key.sample(Mode::Hold, 0, 0);
    }
    assert!(keys.iter().all(|k| k.down == Some(0)));
    keys[0].sample(Mode::Hold, 9, 0);
    assert_eq!(keys[0].down, None);
    assert_eq!(keys[1].down, Some(0));
}
