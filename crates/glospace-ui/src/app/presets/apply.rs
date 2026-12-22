// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
//! Apply consumes the displayed snapshot. Hardware execution revalidates the
//! identity, takes the transaction lock and checks the pair before each operation.
use super::{
    icons::{button, Icon},
    ApplySource, GloSpaceApp, JobEffect, JobTask, Preset, PresetLighting,
};
use crate::app::state::{ApplyFeedback, NoticeKind, Scope};
use eframe::egui;
use glospace_core::presets::{preset_target_matches, validate_device};
use std::borrow::Cow;

impl GloSpaceApp {
    // A completed send is useful for deduplication within this connection only.
    // A saved preference is never evidence of a successful transmission.
    pub(super) fn snapshot<'a>(&self, preset: &'a Preset, id: &str, p: usize) -> Cow<'a, Preset> {
        let mut snapshot = Cow::Borrowed(preset);
        if preset
            .polling_rate_hz
            .is_some_and(|hz| self.sent_rates.get(&(id.to_owned(), p)) == Some(&hz))
        {
            snapshot.to_mut().polling_rate_hz = None;
        }
        snapshot
    }

    pub(in crate::app) fn displayed_apply(
        &mut self,
        ui: &mut egui::Ui,
        preset: &Preset,
        source: ApplySource<'_>,
    ) -> bool {
        let Some(device) = self.selected_descriptor().cloned() else {
            return false;
        };
        let device = &device;
        let Some((id, p, l)) = self.editor_context() else {
            return false;
        };
        let dirty = match source {
            ApplySource::Library(key) => self
                .config
                .presets
                .get(key)
                .is_some_and(|saved| !super::drafts::equivalent(preset, saved)),
            ApplySource::Profile(dirty) => dirty,
        };
        let snapshot = self.snapshot(preset, &id, p);
        let validation = preset.validate().and_then(|_| {
            if ui
                .data(|d| d.get_temp::<bool>(egui::Id::new("incomplete-color")))
                .unwrap_or_default()
            {
                Err("Finish the hex color.".into())
            } else {
                Ok(())
            }
        });
        let can_save = validation.is_ok()
            && !self.is_busy()
            && self.saved_config.is_some()
            && (dirty || self.save_failed);
        let plan = validation
            .and_then(|_| validate_device(&snapshot, device))
            .and_then(|_| {
                glospace_core::planner::Planner::new(&self.config, &id, (p as u8, l as u8))?
                    .review(&snapshot)?
                    .into_manual()
            });
        let matches_target = plan.as_ref().is_ok_and(|ops| {
            self.hardware_profiles.get(&id).is_some_and(|&(a, b)| {
                preset_target_matches(ops, (p as u8, l as u8), (a as u8, b as u8))
            })
        });
        let blocked = match &plan {
            Err(e) => Some(e.clone()),
            _ if !glospace_core::MANUAL_CONFIGURATION => Some("Local editing only".into()),
            Ok(ops) if ops.is_empty() => Some(
                if snapshot.polling_rate_hz != preset.polling_rate_hz {
                    "Polling rate already sent."
                } else {
                    "Choose settings to apply."
                }
                .into(),
            ),
            Ok(ops)
                if !matches_target
                    && matches!(
                        ops.as_slice(),
                        [glospace_core::HardwareOperation::SetPollingRate { .. }]
                    ) =>
            {
                Some(format!("Activate P{} before applying the rate.", p + 1))
            }
            _ if !matches_target => Some(format!(
                "Activate P{} / L{} before applying here.",
                p + 1,
                l + 1
            )),
            _ if self
                .config
                .device(&id)
                .is_none_or(|d| d.profile().layout != preset.layout) =>
            {
                Some("Match the profile and preset layouts.".into())
            }
            _ if self.saved_config.is_none() || self.save_failed => {
                Some("Resolve the configuration error before applying.".into())
            }
            _ if self.is_busy() => Some("Another operation is in progress.".into()),
            _ => None,
        };
        let warning = match &snapshot.lighting {
            Some(PresetLighting::StaticComposition { .. } | PresetLighting::PerKey { .. }) => {
                "Replaces the entire override table."
            }
            Some(PresetLighting::Zones { keybed: None, .. }) => {
                "Side-only changes may be invisible."
            }
            _ => "",
        };
        let owner = egui::Id::new((
            &id,
            &device.path,
            p,
            l,
            self.connection_generations.get(&id),
            self.editing_generation,
            self.revision,
            preset.kind.label(),
            match source {
                ApplySource::Profile(_) => None,
                ApplySource::Library(id) => Some(id),
            },
        ));
        #[cfg(test)]
        ui.data_mut(|d| d.insert_temp(egui::Id::new("apply-owner"), owner));
        let state = match self.apply_feedback {
            Some(ApplyFeedback::Applying(key)) if key == owner && self.is_busy() => "Applying",
            Some(ApplyFeedback::Applied(key, until))
                if key == owner
                    && (matches_target
                        || (plan.as_ref().is_ok_and(Vec::is_empty)
                            && self
                                .hardware_profiles
                                .get(&id)
                                .is_some_and(|pair| pair.0 == p)))
                    && until > std::time::Instant::now()
                    && plan.is_ok() =>
            {
                ui.ctx().request_repaint_after(
                    until.saturating_duration_since(std::time::Instant::now()),
                );
                "Applied"
            }
            _ => "Apply",
        };
        let enabled = blocked.is_none() && state == "Apply";
        #[cfg(test)]
        ui.data_mut(|d| d.insert_temp(egui::Id::new("apply-enabled"), enabled));
        let token = (
            &id,
            p,
            l,
            &device.path,
            self.editing_generation,
            self.revision,
            &source,
            snapshot.polling_rate_hz,
        );
        let debug = ui.make_persistent_id(("debug", preset.kind.label()));
        let mut open = ui.data(|d| d.get_temp::<bool>(debug)).unwrap_or_default();
        let scope = match source {
            ApplySource::Library(key) => Scope::Preset(preset.kind, key.to_owned()),
            ApplySource::Profile(_) => Scope::Profile(preset.kind, (id.clone(), p, l)),
        };
        let notice = self.notice_for(ui.ctx(), &scope, NoticeKind::Info);
        let hint = match (&notice, state) {
            (Some(notice), _) => notice,
            (None, "Apply") => blocked.as_deref().unwrap_or(warning),
            _ => "",
        };
        ui.add(egui::Label::new(egui::RichText::new(hint).small()).truncate())
            .on_hover_text(hint);
        let (save, clicked) = ui
            .horizontal(|ui| {
                if button(ui, Icon::Bug, true, open, "Debug").clicked() {
                    open = !open;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.push_id(token, |ui| {
                        let apply = ui
                            .add_enabled(enabled, egui::Button::new(state))
                            .on_hover_text("Send the displayed settings to the active target")
                            .on_disabled_hover_text(if glospace_core::MANUAL_CONFIGURATION {
                                blocked
                                    .as_deref()
                                    .unwrap_or("Wait for the current operation.")
                            } else {
                                glospace_core::OBSERVATION_ONLY
                            })
                            .clicked();
                        if state == "Applying" {
                            ui.spinner();
                        }
                        let save = ui
                            .add_enabled(can_save, egui::Button::new("Save"))
                            .on_hover_text("Save locally without sending settings")
                            .on_disabled_hover_text("No local edits to save")
                            .clicked();
                        (save, apply)
                    })
                    .inner
                })
                .inner
            })
            .inner;
        if open {
            egui::Window::new(format!("{} · Debug", preset.kind.label()))
                .id(debug.with("window"))
                .open(&mut open)
                .default_width(510.)
                .default_height(640.)
                .vscroll(true)
                .show(ui.ctx(), |ui| {
                    super::debug::panel(ui, self, preset, &plan, blocked.as_deref())
                });
        }
        ui.data_mut(|d| d.insert_temp(debug, open));
        if clicked && enabled {
            let submission = super::super::state::Submission {
                profile: p,
                layer: l,
                preset: snapshot.into_owned(),
                from_profile: matches!(source, ApplySource::Profile(_)),
            };
            self.start_job(
                ui.ctx(),
                "Applying",
                JobEffect::Tool,
                JobTask::Preset(device.clone(), submission.preset.clone(), p as u8, l as u8),
            );
            if let Some(target) = self.pending_target.as_mut() {
                target.submission = Some(submission);
                self.apply_feedback = Some(ApplyFeedback::Applying(owner));
                self.job_label = None;
                self.notice = None;
                self.status.clear();
                ui.ctx().request_repaint();
            }
        }
        save
    }
}
