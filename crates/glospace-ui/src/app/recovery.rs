// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
//! The paused state and its guided way out. Every decision is made in
//! `glospace_core::recovery`. This only shows the steps and passes answers on.
use super::GloSpaceApp;
use eframe::egui;
#[cfg(not(test))]
use glospace_core::recovery::StoppedKeyboard;
use glospace_core::{
    recovery::{Health, Progress, Reconnected, Step},
    shared_solid::{self, HEALTH, RECOVERED, RECOVERY_REASON},
    Standing, Stop,
};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};

pub(super) enum Update {
    Step(Progress),
    // Absent only in offline tests.
    Returned(Option<Box<Reconnected>>),
    Finished(Result<(), String>),
}

pub(super) enum View {
    Waiting(Option<Progress>),
    Ask(Option<Box<Reconnected>>, [bool; HEALTH.len()]),
    Checking,
    Done(Result<(), String>),
}

pub(super) struct Recovery {
    pub(super) view: View,
    pub(super) updates: Option<Receiver<Update>>,
    cancelled: Arc<AtomicBool>,
}

impl Recovery {
    pub(super) fn running(&self) -> bool {
        !matches!(self.view, View::Done(_))
    }
}

impl Drop for Recovery {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }
}

/// A program that works for a moment does not end a stop shown before.
fn stop_after<E>(standing: Result<Standing, E>, shown: Option<Stop>) -> Option<Stop> {
    match standing {
        Ok(Standing::Stopped(stop)) => Some(stop),
        Ok(Standing::Clear) => None,
        Ok(Standing::InUse) => shown,
        Err(_) => Some(Stop {
            reason: "The keyboard safety record cannot be read.",
            recoverable: false,
        }),
    }
}

impl GloSpaceApp {
    /// Reads the local record. Never touches the keyboard.
    #[cfg(not(test))]
    pub(super) fn refresh_stop(&mut self) {
        self.stop = stop_after(glospace_core::standing(), self.stop);
    }
    #[cfg(test)]
    pub(super) fn refresh_stop(&mut self) {}

    #[cfg(not(test))]
    fn start_recovery(&mut self, ctx: &egui::Context) {
        let (sender, receiver) = std::sync::mpsc::channel();
        let cancelled = Arc::new(AtomicBool::new(false));
        let (flag, repaint) = (cancelled.clone(), ctx.clone());
        std::thread::spawn(move || {
            let send = |update| {
                let _ = sender.send(update);
                repaint.request_repaint();
            };
            let returned = StoppedKeyboard::lease()
                .and_then(|k| k.await_power_removal(&flag, &mut |step| send(Update::Step(step))));
            send(match returned {
                Ok(keyboard) => Update::Returned(Some(Box::new(keyboard))),
                Err(e) => Update::Finished(Err(e)),
            });
        });
        self.recovery = Some(Recovery {
            view: View::Waiting(None),
            updates: Some(receiver),
            cancelled,
        });
    }
    #[cfg(test)]
    fn start_recovery(&mut self, _: &egui::Context) {
        self.recovery = Some(Recovery {
            view: View::Waiting(None),
            updates: None,
            cancelled: Default::default(),
        });
    }

    #[cfg(not(test))]
    fn finish_recovery(
        ctx: &egui::Context,
        keyboard: Option<Box<Reconnected>>,
        health: Health,
    ) -> Receiver<Update> {
        let (sender, receiver) = std::sync::mpsc::channel();
        let repaint = ctx.clone();
        std::thread::spawn(move || {
            let result = keyboard
                .ok_or("Missing keyboard".into())
                .and_then(|k| k.finish(health));
            let _ = sender.send(Update::Finished(result));
            repaint.request_repaint();
        });
        receiver
    }
    #[cfg(test)]
    fn finish_recovery(
        _: &egui::Context,
        _: Option<Box<Reconnected>>,
        _: Health,
    ) -> Receiver<Update> {
        std::sync::mpsc::channel().1
    }

    pub(super) fn poll_recovery(&mut self) {
        let Some(recovery) = &mut self.recovery else {
            return;
        };
        loop {
            let update = match recovery.updates.as_ref().map(Receiver::try_recv) {
                Some(Ok(update)) => update,
                Some(Err(TryRecvError::Disconnected)) if recovery.running() => {
                    Update::Finished(Err("Recovery stopped. Access stays paused.".into()))
                }
                _ => return,
            };
            match update {
                Update::Step(step) => recovery.view = View::Waiting(Some(step)),
                Update::Returned(keyboard) => {
                    recovery.updates = None;
                    recovery.view = View::Ask(keyboard, Default::default());
                }
                Update::Finished(result) => {
                    recovery.updates = None;
                    recovery.view = View::Done(result);
                    self.refresh_stop();
                    return;
                }
            }
        }
    }

    /// Stays visible on every page until the stop is gone.
    pub(super) fn paused_banner(&mut self, ui: &mut egui::Ui) {
        if let Some(stop) = self.stop {
            let attention = ui.visuals().warn_fg_color;
            egui::Frame::new()
                .stroke(egui::Stroke::new(1., attention))
                .corner_radius(6)
                .inner_margin(egui::Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal_wrapped(|ui| {
                        let title = egui::RichText::new("Keyboard access is paused.");
                        ui.label(title.color(attention).strong().size(17.));
                        ui.label(stop.reason);
                        if !stop.recoverable {
                            ui.label("Local editing still works. See the recovery guide.");
                        } else if ui
                            .add_enabled(!self.is_busy(), egui::Button::new("Recover"))
                            .clicked()
                        {
                            self.start_recovery(ui.ctx());
                        }
                    });
                });
            ui.add_space(6.);
        }
        self.recovery_window(ui.ctx());
    }

    fn recovery_window(&mut self, ctx: &egui::Context) {
        let Some(recovery) = &mut self.recovery else {
            return;
        };
        let mut close = false;
        let mut check = false;
        egui::Window::new("Recover keyboard access")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_width(380.);
                match &mut recovery.view {
                    View::Waiting(progress) => {
                        ui.label(RECOVERY_REASON);
                        if let Some(why) = progress.and_then(|p| p.restarted) {
                            ui.add_space(6.);
                            ui.colored_label(
                                ui.visuals().warn_fg_color,
                                shared_solid::restart_text(why),
                            );
                        }
                        let step = progress.map(|p| p.step);
                        ui.add_space(6.);
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(
                                    step.map_or("Starting…", shared_solid::step_text),
                                )
                                .strong(),
                            )
                            .wrap(),
                        );
                        if let Some(Step::LeaveConnected(left) | Step::KeepUnplugged(left)) = step {
                            ui.label(format!("{} s left", left.as_secs() + 1));
                        }
                        ui.add_space(6.);
                        close = ui.button("Cancel").clicked();
                    }
                    View::Ask(_, answers) => {
                        ui.label("Tick what you saw:");
                        for (answer, text) in answers.iter_mut().zip(HEALTH) {
                            ui.checkbox(answer, text);
                        }
                        ui.add_space(6.);
                        ui.horizontal(|ui| {
                            check = ui
                                .add_enabled(answers.iter().all(|a| *a), egui::Button::new("Continue"))
                                .clicked();
                            close = ui.button("Something is wrong").clicked();
                        });
                    }
                    View::Checking => {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label("Checking for about 10 seconds. Leave Fn, profile and knob controls alone.");
                        });
                    }
                    View::Done(result) => {
                        ui.label(result.as_ref().map_or_else(String::as_str, |_| RECOVERED));
                        ui.add_space(6.);
                        close = ui.button("Close").clicked();
                    }
                }
            });
        if check {
            if let View::Ask(keyboard, answers) = &mut recovery.view {
                let [same_keyboard, lights_went_out, works_normally] = *answers;
                let health = Health {
                    same_keyboard,
                    lights_went_out,
                    works_normally,
                };
                recovery.updates = Some(Self::finish_recovery(ctx, keyboard.take(), health));
                recovery.view = View::Checking;
            }
        } else if close {
            let wrong = matches!(recovery.view, View::Ask(..));
            self.recovery = None;
            if wrong {
                self.status = "Access stays paused. If the keyboard does not work normally, contact Glorious support.".into();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::render::{header_frame, press};
    use super::*;
    use crate::model::AppConfig;
    use glospace_core::recovery::Restart;

    fn click(app: &mut GloSpaceApp, ctx: &egui::Context, label: &str) {
        for _ in 0..3 {
            header_frame(app, ctx, 1280., vec![]);
        }
        let frame = header_frame(app, ctx, 1280., vec![]);
        let pos = frame
            .iter()
            .find(|(t, _)| t == label)
            .unwrap_or_else(|| panic!("missing {label} {frame:?}"))
            .1;
        for down in [true, false] {
            header_frame(app, ctx, 1280., press(pos, down));
        }
    }

    fn paused(recoverable: bool) -> (GloSpaceApp, egui::Context) {
        let mut app = GloSpaceApp::from_config(
            AppConfig::default(),
            "/not-a-config".into(),
            String::new(),
            true,
        );
        app.stop = Some(Stop {
            reason: "Fixture reason.",
            recoverable,
        });
        (app, egui::Context::default())
    }

    fn text(app: &mut GloSpaceApp, ctx: &egui::Context) -> String {
        header_frame(app, ctx, 1280., vec![]);
        let frame = header_frame(app, ctx, 1280., vec![]);
        frame.into_iter().map(|(t, _)| t + "\n").collect()
    }

    #[test]
    fn a_stop_stays_visible_while_another_program_works() {
        let stop = Stop {
            reason: "Fixture reason.",
            recoverable: true,
        };
        let reason = |standing, shown| stop_after(standing, shown).map(|s: Stop| s.reason);
        type Read = Result<Standing, ()>;
        assert_eq!(
            reason(Read::Ok(Standing::InUse), Some(stop)),
            Some(stop.reason)
        );
        assert_eq!(reason(Read::Ok(Standing::InUse), None), None);
        assert_eq!(reason(Read::Ok(Standing::Clear), Some(stop)), None);
        assert_eq!(
            reason(Read::Ok(Standing::Stopped(stop)), None),
            Some(stop.reason)
        );
        assert!(!stop_after(Read::Err(()), None).unwrap().recoverable);
    }

    #[test]
    fn unsupported_stops_offer_no_way_around() {
        let (mut app, ctx) = paused(false);
        let shown = text(&mut app, &ctx);
        assert!(shown.contains("Keyboard access is paused.") && shown.contains("Fixture reason."));
        assert!(!shown.lines().any(|t| t == "Recover"));
    }

    #[test]
    fn recovery_follows_the_watched_steps_and_needs_every_answer() {
        let (mut app, ctx) = paused(true);
        click(&mut app, &ctx, "Recover");
        assert!(app.is_busy());
        let (send, receive) = std::sync::mpsc::channel();
        app.recovery.as_mut().unwrap().updates = Some(receive);
        for (step, restarted) in [
            (Step::Connect, Some(Restart::TooEarly)),
            (Step::Unplug, None),
            (Step::PlugIn, None),
        ] {
            let progress = Progress { step, restarted };
            send.send(Update::Step(progress)).unwrap();
            app.poll_recovery();
            // Compare words, because longer texts wrap into several lines.
            let shown = text(&mut app, &ctx).replace('\n', " ");
            assert!(shown.contains(shared_solid::step_text(step)), "{shown}");
            let early = shared_solid::restart_text(Restart::TooEarly);
            assert_eq!(shown.contains(early), restarted.is_some());
            assert!(shown.contains("should clear"));
        }
        send.send(Update::Returned(None)).unwrap();
        app.poll_recovery();
        for answer in HEALTH {
            click(&mut app, &ctx, "Continue");
            assert!(matches!(app.recovery.as_ref().unwrap().view, View::Ask(..)));
            click(&mut app, &ctx, answer);
        }
        click(&mut app, &ctx, "Continue");
        assert!(matches!(
            app.recovery.as_ref().unwrap().view,
            View::Checking
        ));
        // The worker ended without a result. The stop stays.
        app.poll_recovery();
        assert!(text(&mut app, &ctx).contains("Access stays paused."));
        assert!(app.stop.is_some());
        click(&mut app, &ctx, "Close");
        assert!(app.recovery.is_none() && !app.is_busy());
    }

    #[test]
    fn a_reported_problem_or_cancel_keeps_the_stop() {
        for (view, button) in [
            (View::Waiting(None), "Cancel"),
            (View::Ask(None, [true, true, false]), "Something is wrong"),
        ] {
            let (mut app, ctx) = paused(true);
            click(&mut app, &ctx, "Recover");
            let recovery = app.recovery.as_mut().unwrap();
            recovery.view = view;
            let cancelled = recovery.cancelled.clone();
            click(&mut app, &ctx, button);
            assert!(app.recovery.is_none() && app.stop.is_some());
            assert!(cancelled.load(Ordering::Relaxed));
        }
    }
}
