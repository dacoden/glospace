// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
//! Linux uses swap interval zero because occluded Wayland surfaces can stop
//! receiving callbacks. Bound bursts without waiting for a compositor callback.
use eframe::egui::{Event, RawInput};
use std::time::{Duration, Instant};

const INTERVAL: Duration = Duration::from_nanos(1_000_000_000 / 60);

#[derive(Default)]
pub(super) struct Pacer {
    last: Option<Instant>,
}

fn wait(elapsed: Duration, events: &[Event]) -> Duration {
    // Includes automatic tooltip/hover repaints. Clicks, releases, text,
    // keyboard input, scrolling and focus changes always run immediately.
    if events
        .iter()
        .all(|e| matches!(e, Event::PointerMoved(_) | Event::MouseMoved(_)))
    {
        INTERVAL.saturating_sub(elapsed)
    } else {
        Duration::ZERO
    }
}

impl Pacer {
    pub(super) fn pace(&mut self, input: &RawInput) {
        if let Some(last) = self.last {
            let delay = wait(last.elapsed(), &input.events);
            if !delay.is_zero() {
                std::thread::sleep(delay);
            }
        }
        self.last = Some(Instant::now());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_burst_redraws_are_paced() {
        let motion = Event::PointerMoved(eframe::egui::Pos2::ZERO);
        assert_eq!(wait(Duration::ZERO, &[]), INTERVAL);
        assert_eq!(
            wait(Duration::from_millis(1), std::slice::from_ref(&motion)),
            INTERVAL - Duration::from_millis(1)
        );
        assert_eq!(wait(Duration::from_secs(2), &[]), Duration::ZERO);
        assert_eq!(
            wait(Duration::ZERO, &[motion, Event::Text("x".into())]),
            Duration::ZERO
        );
        for pressed in [false, true] {
            assert_eq!(
                wait(
                    Duration::ZERO,
                    &[Event::PointerButton {
                        pos: eframe::egui::Pos2::ZERO,
                        button: eframe::egui::PointerButton::Primary,
                        pressed,
                        modifiers: Default::default()
                    }]
                ),
                Duration::ZERO
            );
        }
    }
}
