// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
//! Explicit, focused egui recording only. No global hook, text, paste
//! contents, input-device handle, playback or auto-save.
use super::{egui, macros, Event, GloSpaceApp};
use crate::app::Page;

pub(super) struct Capture {
    frame: u64,
    events: Vec<Event>,
    last: f64,
}
impl Capture {
    pub(super) fn new(frame: u64) -> Self {
        Self {
            frame,
            events: vec![],
            last: 0.,
        }
    }
    fn collect(
        &mut self,
        frame: u64,
        now: f64,
        events: &[egui::Event],
        limit: usize,
    ) -> Result<(), &'static str> {
        if self.frame == frame {
            return Ok(());
        }
        self.frame = frame;
        for event in events {
            let egui::Event::Key {
                physical_key,
                pressed,
                repeat: false,
                modifiers,
                ..
            } = event
            else {
                continue;
            };
            let key = physical_key.ok_or("Missing physical key. Use the event editor.")?;
            if !modifiers.is_none() {
                return Err("Use the event editor for modifier combinations.");
            }
            let label = match key {
                egui::Key::ArrowDown => "Down arrow",
                egui::Key::ArrowUp => "Up arrow",
                egui::Key::ArrowRight => "Right arrow",
                egui::Key::ArrowLeft => "Left arrow",
                egui::Key::PageUp => "Page Up",
                egui::Key::PageDown => "Page Down",
                egui::Key::OpenBracket => "Left bracket",
                egui::Key::CloseBracket => "Right bracket",
                egui::Key::Equals => "Equal",
                egui::Key::Backtick => "Backquote",
                _ => key.name(),
            };
            let Some((input, _, _)) = macros::inputs().find(|(_, _, name)| *name == label) else {
                return Err("Unsupported key. Use the event editor.");
            };
            if self.events.len() >= limit {
                return Err("Event limit reached. Record a shorter sequence.");
            }
            if let Some(last) = self.events.last_mut() {
                let elapsed = ((now - self.last) * 1000.).round();
                if !(0.0..=65535.).contains(&elapsed) {
                    return Err("Delay exceeds the supported range.");
                }
                last.delay_ms = (elapsed as u16).max(1);
            }
            self.events.push(Event {
                input,
                press: *pressed,
                delay_ms: 1,
            });
            self.last = now;
        }
        Ok(())
    }
}

impl GloSpaceApp {
    /// Replace the ordinary editor while armed so typing in another field
    /// cannot become an event. Cancel on any focus loss, even within a frame.
    pub(in crate::app) fn capture_frame(&mut self, ui: &mut egui::Ui) -> bool {
        if self.macro_editor.capture.is_none() {
            return false;
        }
        if self.page != Page::Macros
            || self.selected_descriptor().is_none()
            || ui.input(|i| {
                !i.focused
                    || i.events
                        .iter()
                        .any(|e| matches!(e, egui::Event::WindowFocused(false)))
            })
        {
            self.macro_editor.capture = None;
            self.notify(
                super::Scope::Page(super::super::Page::Macros),
                "Recording discarded · Focus or device changed",
            );
            return false;
        }
        let editor = &mut self.macro_editor;
        let Some(d) = editor.draft.as_mut() else {
            editor.capture = None;
            return false;
        };
        let rec = editor.capture.as_mut().unwrap();
        let frame = ui.ctx().cumulative_frame_nr();
        let mut stop = false;
        let mut discard = false;
        ui.add_space(40.);
        ui.vertical_centered(|ui| {
            ui.heading("Recording keys");
            ui.label(format!("{} · {} events", d.seq.name, rec.events.len()));
            ui.label("Use unmodified keys here. Add modifiers and mouse buttons manually. Leaving this window discards the recording.");
            ui.label("Release all keys, then click Stop to append to the draft.");
            stop = ui.button("Stop recording").clicked();
            discard = ui.button("Discard recording").clicked();
        });
        if discard {
            editor.capture = None;
        } else if stop {
            let recorded = editor.capture.take().unwrap();
            d.seq.events.extend(recorded.events);
        } else if let Err(reason) = ui.input(|i| {
            rec.collect(
                frame,
                i.time,
                &i.events,
                macros::MAX_EVENTS - d.seq.events.len(),
            )
        }) {
            editor.capture = None;
            self.status = format!("Recording discarded. {reason}");
        }
        if self.macro_editor.capture.is_none() {
            ui.ctx().request_repaint();
        }
        true
    }
}

#[test]
fn only_fresh_physical_edges_and_bounded_frame_intervals() {
    let edge = |physical_key, pressed, repeat| egui::Event::Key {
        key: egui::Key::A,
        physical_key,
        pressed,
        repeat,
        modifiers: egui::Modifiers::NONE,
    };
    let a = Some(egui::Key::A);
    let mut rec = Capture::new(0);
    rec.collect(0, 0., &[edge(a, true, false)], 2).unwrap();
    assert!(rec.events.is_empty());
    rec.collect(1, 1., &[edge(a, true, false), edge(a, true, true)], 2)
        .unwrap();
    rec.collect(1, 1., &[edge(a, true, false)], 2).unwrap();
    rec.collect(2, 1.25, &[edge(a, false, false)], 2).unwrap();
    assert_eq!(rec.events.len(), 2);
    assert_eq!(rec.events[0].delay_ms, 250);
    assert!(!rec.events[1].press);
    assert!(rec.collect(3, 1.5, &[edge(a, true, false)], 2).is_err());
    assert!(rec.collect(4, 2., &[edge(None, true, false)], 3).is_err());
    assert!(rec.collect(5, 70., &[edge(a, true, false)], 3).is_err());
    assert_eq!(rec.events.len(), 2);
}
