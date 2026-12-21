// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
//! Follow confirmed hardware selection without replacing staged settings.
use super::GloSpaceApp;
use crate::model::{LAYER_COUNT, PROFILE_COUNT};
use glospace_core::monitor::MonitorStatus;
use std::collections::BTreeSet;

pub(super) type EditorContext = (String, usize, usize);

#[derive(Default)]
pub(super) struct EditorDrafts {
    context: Option<EditorContext>,
    pub(super) visited: BTreeSet<String>,
}

// A diagnostic only. Never return an executable plan to an observer.
pub(super) struct SavedReview {
    pub lighting: Vec<String>,
    pub travel: usize,
    pub latency: Option<u32>,
    pub polling: u32,
}

impl GloSpaceApp {
    pub(super) fn saved_review(&self, id: &str, p: usize, l: usize) -> Result<SavedReview, String> {
        use glospace_core::presets::{validate_device, Preset, PresetKind};
        let device = self
            .selected_descriptor()
            .filter(|d| d.id == id)
            .ok_or("Select one connected keyboard.")?;
        if self.is_busy()
            || self.save_failed
            || self.hardware_profiles.get(id) != Some(&(p, l))
            || self
                .editor_context()
                .as_ref()
                .is_none_or(|(_, profile, layer)| (*profile, *layer) != (p, l))
        {
            return Err(
                "Saved review needs an idle keyboard with a matching active profile and layer."
                    .into(),
            );
        }
        let profile = self
            .saved_config
            .as_ref()
            .and_then(|c| c.device(id))
            .and_then(|d| d.profiles.get(p))
            .ok_or("No saved profile for this keyboard.")?;
        let lights = Preset::workspace_draft(PresetKind::Lighting, profile, l)?;
        let performance = Preset::workspace_draft(PresetKind::Performance, profile, l)?;
        validate_device(&lights, device)?;
        let planner = glospace_core::planner::Planner::new(
            self.saved_config.as_ref().ok_or("Missing saved settings")?,
            id,
            (p as u8, l as u8),
        )?;
        let lighting = planner
            .review(&lights)?
            .into_manual()?
            .iter()
            .map(|op| op.description())
            .collect();
        let travel = planner
            .review(&performance)?
            .into_manual()?
            .iter()
            .filter(|op| {
                matches!(
                    op,
                    glospace_core::HardwareOperation::SetActuation { .. }
                        | glospace_core::HardwareOperation::SetRapidTrigger { .. }
                )
            })
            .count();
        Ok(SavedReview {
            lighting,
            travel,
            latency: performance.input_latency_ms,
            polling: profile.polling_rate_hz,
        })
    }

    pub(super) fn forget_connection(&mut self, id: &str) {
        if self.selected_device_id.as_deref() == Some(id) {
            self.cancel_consent();
            self.selected_device_id = None;
            if self.page != super::Page::Settings {
                self.page = super::Page::Overview;
            }
            self.editing_generation = self.editing_generation.wrapping_add(1);
            self.sync_editors();
            self.status = "Device disconnected; select a connected device in Overview".into();
        }
        self.editor_drafts.visited.remove(id);
        self.last_apply.remove(id);
        self.sent_rates.retain(|(device, _), _| device != id);
        self.hardware_profiles.remove(id);
        *self.connection_generations.entry(id.into()).or_default() += 1;
        self.last_hardware_profiles.remove(id);
        *self.observation_generations.entry(id.into()).or_default() += 1;
        self.firmware.remove(id);
        self.firmware_updates.remove(id);
        self.firmware_artifacts.remove(id);
        self.firmware_downloads.remove(id);
    }
    pub(super) fn editor_context(&self) -> Option<EditorContext> {
        let id = self.selected_device_id.as_ref()?;
        let settings = self.config.device(id)?;
        Some((
            id.clone(),
            settings.selected_profile,
            settings.selected_layer,
        ))
    }

    /// The editors own typed drafts. A transition switches their lookup keys only.
    pub(super) fn sync_editors(&mut self) {
        let next = self.editor_context();
        if self.editor_drafts.context == next {
            return;
        }
        for editor in [
            &mut self.preset_editor,
            &mut self.lighting_preset_editor,
            &mut self.mapping_editor,
        ] {
            editor.switch_source(
                self.editor_drafts.context.as_ref(),
                next.as_ref(),
                &self.config,
            );
        }
        self.editor_drafts.context = next;
        self.cancel_consent();
    }

    pub(super) fn select_editing_pair(&mut self, id: &str, pair: (usize, usize)) {
        if pair.0 >= PROFILE_COUNT || pair.1 >= LAYER_COUNT {
            return;
        }
        let Some(settings) = self.config.device_mut(id) else {
            return;
        };
        if settings
            .profiles
            .get(pair.0)
            .and_then(|p| p.layers.get(pair.1))
            .is_none()
        {
            return;
        }
        if (settings.selected_profile, settings.selected_layer) != pair {
            self.revision = self.revision.wrapping_add(1);
            self.editing_generation = self.editing_generation.wrapping_add(1);
        }
        settings.selected_profile = pair.0;
        settings.selected_layer = pair.1;
        settings.profile_mut().selected_layer = pair.1;
        if self.selected_device_id.as_deref() == Some(id) {
            self.sync_editors();
        }
        // Selection alone neither saves configuration nor starts a hardware job.
    }

    pub(super) fn observe_hardware(&mut self, id: &str, pair: (usize, usize), follow: bool) {
        if pair.0 >= PROFILE_COUNT || pair.1 >= LAYER_COUNT {
            return;
        }
        let generation = self
            .observation_generations
            .entry(id.to_owned())
            .or_default();
        *generation = generation.wrapping_add(1);
        // The archived rate setter uses a fixed slot. A send receipt from an
        // earlier profile cannot suppress a later explicit request on return.
        if self
            .hardware_profiles
            .get(id)
            .is_none_or(|old| old.0 != pair.0)
        {
            self.sent_rates.retain(|(device, _), _| device != id);
        }
        self.hardware_profiles.insert(id.to_owned(), pair);
        let changed = self.last_hardware_profiles.insert(id.to_owned(), pair) != Some(pair);
        if changed && follow && self.selected_device_id.as_deref() == Some(id) {
            self.select_editing_pair(id, pair);
        } else if changed && follow {
            // A real transition while another device was selected takes precedence
            // when we return. Repeated observations must not undo manual edits.
            self.editor_drafts.visited.remove(id);
        }
    }

    pub(super) fn accept_monitor_status(&mut self, status: Option<MonitorStatus>) {
        let Some(mut status) = status else {
            self.hardware_profiles.clear();
            self.sent_rates.clear();
            return;
        };
        // A clock jump or malformed future timestamp must not pin this session to
        // a stale tuple and make subsequent valid publications look older.
        let now = glospace_core::monitor::unix_seconds();
        if self
            .last_monitor_status
            .as_ref()
            .is_some_and(|s| s.observed_at > now)
        {
            self.last_monitor_status = None;
        }
        if status.observed_at > now {
            self.hardware_profiles.clear();
            self.sent_rates.clear();
            return;
        }
        // Never attach an observation to an ambiguous endpoint.
        let mut ids = BTreeSet::new();
        let mut paths = BTreeSet::new();
        let mut ambiguous = BTreeSet::new();
        for d in &status.devices {
            // Always record both dimensions. A repeated ID may itself
            // introduce a path shared by a third row.
            let new_id = ids.insert(&d.id);
            let new_path = paths.insert(&d.path);
            if !new_id || !new_path {
                for other in &status.devices {
                    if other.id == d.id || other.path == d.path {
                        ambiguous.insert(other.id.clone());
                    }
                }
            }
        }
        status.devices.retain(|d| !ambiguous.contains(&d.id));
        if let Some(previous) = &self.last_monitor_status {
            if status.observed_at < previous.observed_at {
                return;
            }
            if status.observed_at == previous.observed_at && status.devices == previous.devices {
                // Recover the indicator after a transient file-read failure, but
                // never replace a newer direct query with this same old file.
                for device in status.devices {
                    if let (Some(profile), Some(layer)) = (device.profile, device.layer) {
                        let pair = (usize::from(profile), usize::from(layer));
                        if self.last_hardware_profiles.get(&device.id) == Some(&pair) {
                            self.hardware_profiles.insert(device.id, pair);
                        }
                    }
                }
                return;
            }
        }
        let disappeared: Vec<_> = self
            .devices
            .iter()
            .filter(|known| {
                !status
                    .devices
                    .iter()
                    .any(|d| d.id == known.id && d.path == known.path)
            })
            .map(|d| d.id.clone())
            .collect();
        for id in &disappeared {
            self.forget_connection(id);
        }
        self.devices.retain(|d| !disappeared.contains(&d.id));
        self.inventory_refresh_pending |= status.devices.iter().any(|d| {
            !self
                .devices
                .iter()
                .any(|known| known.id == d.id && known.path == d.path)
        });
        self.last_monitor_status = Some(status.clone());
        self.hardware_profiles
            .retain(|id, _| status.devices.iter().any(|d| &d.id == id));
        for device in status.devices {
            match (device.profile, device.layer) {
                (Some(profile), Some(layer))
                    if usize::from(profile) < PROFILE_COUNT && usize::from(layer) < LAYER_COUNT =>
                {
                    self.observe_hardware(&device.id, (profile.into(), layer.into()), true);
                }
                _ => {
                    *self
                        .observation_generations
                        .entry(device.id.clone())
                        .or_default() += 1;
                    self.hardware_profiles.remove(&device.id);
                    self.sent_rates.retain(|(id, _), _| id != &device.id);
                }
            }
        }
        // Unknown/busy/missing state never discards drafts or turns a repeated
        // observation into a physical transition. Layout is the target draft's
        // layout, not the daemon's saved-file layout or USB model label.
    }
}

#[cfg(test)]
mod tests;
