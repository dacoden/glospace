// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
//! Saved presets are shared library entries. Which entry is open belongs to
//! a device. Transient selections and generated key tables are not edits.
use super::{Editor, Preset, PresetLighting};
use crate::app::{brightness::same_step, state::Scope, synchronization::EditorContext};
use glospace_core::model::AppConfig;

impl Editor {
    pub(in crate::app) fn switch_source(
        &mut self,
        previous: Option<&EditorContext>,
        next: Option<&EditorContext>,
        config: &AppConfig,
    ) {
        // The target pair is bound again at Apply. A library entry belongs to
        // neither the old profile nor the new one.
        if previous.zip(next).is_some_and(|(a, b)| a.0 == b.0) {
            return;
        }
        if let Some(key) = previous {
            self.sources
                .insert(key.0.clone(), std::mem::take(&mut self.selected));
        }
        if previous.is_none() && !self.selected.is_empty() {
            return;
        }
        self.selected = next
            .and_then(|key| self.sources.remove(&key.0))
            .filter(|id| config.presets.contains_key(id))
            .unwrap_or_default();
    }

    /// Whether one library entry has edits that are not in the saved library.
    pub(super) fn library_dirty(&self, config: &AppConfig, id: &str) -> bool {
        self.drafts.get(id).is_some_and(|draft| {
            config
                .presets
                .get(id)
                .is_none_or(|saved| !equivalent(draft, saved))
        })
    }

    #[cfg(test)]
    pub(super) fn unsaved(&self, config: &AppConfig) -> usize {
        self.drafts
            .keys()
            .filter(|id| self.library_dirty(config, id))
            .count()
    }

    /// Unsaved edits in the entry or profile draft currently on screen.
    pub(super) fn dirty(&self, app: &super::GloSpaceApp) -> bool {
        if self.selected.is_empty() {
            self.profile_dirty(app)
        } else {
            self.library_dirty(&app.config, &self.selected)
        }
    }

    pub(super) fn scope(&self, app: &super::GloSpaceApp) -> Scope {
        match app.editor_context() {
            _ if !self.selected.is_empty() => Scope::Preset(self.kind, self.selected.clone()),
            Some(context) => Scope::Profile(self.kind, context),
            None => Scope::Page(app.page),
        }
    }
}

// Compare storage intent, not just emitted bytes. In particular a custom key
// that matches its generated default must still survive later base changes.
pub(super) fn equivalent(draft: &Preset, saved: &Preset) -> bool {
    if draft == saved {
        return true;
    }
    let mut normalized = draft.clone();
    let mut original = saved.clone();
    let (Some(a), Some(b)) = (&mut normalized.lighting, &mut original.lighting) else {
        return false;
    };
    if std::mem::discriminant(a) != std::mem::discriminant(b) {
        return false;
    }
    // Requests inside one hardware step encode identically. Individual key colors
    // are absent here because each percent scales their RGB bytes.
    for (a, b) in steps(a).into_iter().zip(steps(b)) {
        if let (Some(a), Some(b)) = (a, b) {
            if same_step(*a, *b) {
                *a = *b;
            }
        }
    }
    normalized == original
}

/// Base level, side level and speed, in a fixed order for each scope.
fn steps(scope: &mut PresetLighting) -> [Option<&mut u8>; 4] {
    use PresetLighting::*;
    match scope {
        Zones { keybed, side } => [
            keybed.as_mut().map(|c| &mut c.brightness),
            side.as_mut().map(|c| &mut c.brightness),
            None,
            None,
        ],
        Solid { color } => [Some(&mut color.brightness), None, None, None],
        LinkedBreathing { color, speed }
        | Wave1 { color, speed }
        | Wave2 { color, speed }
        | SpiralingWave { color, speed }
        | Matrix2 { color, speed }
        | Matrix3 { color, speed }
        | FastRunWithoutTrace { color, speed }
        | DigitalTimes { color, speed }
        | Kamehemeha { color, speed }
        | Pingpong { color, speed }
        | RippleGraff { color, speed }
        | PassWithoutTrace { color, speed }
        | Surmount { color, speed } => [Some(&mut color.brightness), Some(speed), None, None],
        GloriousMode { brightness, speed }
        | AcidMode { brightness, speed }
        | Rainbow { brightness, speed }
        | HeartbeatSensor { brightness, speed } => [Some(brightness), Some(speed), None, None],
        StaticComposition {
            outer,
            outer_breathing_speed,
            outer_palette,
            outer_effect,
            ..
        } => [
            Some(&mut outer.brightness),
            outer_breathing_speed.as_mut(),
            outer_palette.as_mut().map(|p| &mut p.speed),
            outer_effect.as_mut().map(|e| &mut e.speed),
        ],
        Off {} | PerKey { .. } => [None, None, None, None],
    }
}

impl Editor {
    // Editors own layer drafts. Only polling is shared across layers.
    fn context(&self, app: &super::GloSpaceApp) -> Option<EditorContext> {
        app.editor_context()
    }

    // The layout is profile-wide, even when a different layer owns the draft.
    pub(in crate::app) fn has_layer_draft(&self, id: &str, profile: usize) -> bool {
        self.profiles
            .keys()
            .any(|(device, p, _)| device == id && *p == profile)
    }

    pub(in crate::app) fn profile_dirty(&self, app: &super::GloSpaceApp) -> bool {
        self.context(app).is_some_and(|k| {
            self.profiles.contains_key(&k)
                || self.rates.get(&(k.0.clone(), k.1)).is_some_and(|hz| {
                    app.config
                        .device(&k.0)
                        .is_none_or(|d| *hz != d.profile().polling_rate_hz)
                })
        })
    }

    pub(super) fn baseline(&self, app: &super::GloSpaceApp) -> Result<Preset, String> {
        let (id, _, _) = app.editor_context().ok_or("Select a keyboard")?;
        let device = app.config.device(&id).ok_or("Missing device settings")?;
        let mut preset =
            Preset::workspace_draft(self.kind, device.profile(), device.selected_layer)?;
        // A saved rate is a display default, never automatic consent.
        preset.polling_rate_hz = None;
        Ok(preset)
    }

    pub(super) fn current(&self, app: &super::GloSpaceApp) -> Result<Preset, String> {
        if !self.selected.is_empty() {
            return self
                .drafts
                .get(&self.selected)
                .or_else(|| app.config.presets.get(&self.selected))
                .filter(|p| p.kind == self.kind)
                .cloned()
                .ok_or("Choose a preset".into());
        }
        let key = self.context(app).ok_or("Select a keyboard")?;
        let mut draft = match self.profiles.get(&key) {
            Some(p) => p.clone(),
            None => self.baseline(app)?,
        };
        draft.polling_rate_hz = self.rates.get(&(key.0, key.1)).copied();
        Ok(draft)
    }

    pub(super) fn stage(&mut self, app: &super::GloSpaceApp, mut draft: Preset) {
        if !self.selected.is_empty() {
            self.drafts.insert(self.selected.clone(), draft);
            return;
        }
        let Some(key) = self.context(app) else { return };
        let rate_key = (key.0.clone(), key.1);
        if let Some(rate) = draft.polling_rate_hz.take() {
            self.rates.insert(rate_key, rate);
        } else {
            self.rates.remove(&rate_key);
        }
        if self
            .baseline(app)
            .is_ok_and(|base| equivalent(&draft, &base))
        {
            self.profiles.remove(&key);
        } else {
            self.profiles.insert(key, draft);
        }
    }

    pub(super) fn discard_profile(&mut self, app: &super::GloSpaceApp) {
        if let Some(key) = self.context(app) {
            self.profiles.remove(&key);
            self.rates.remove(&(key.0, key.1));
            self.draft_epoch = self.draft_epoch.wrapping_add(1);
        }
    }

    pub(super) fn save(&mut self, app: &mut super::GloSpaceApp, draft: Preset) {
        if !self.selected.is_empty() {
            let result = app.config.update_preset(&self.selected, draft);
            self.mutation(app, result);
            return;
        }
        let Some((id, _, _)) = self.context(app) else {
            return;
        };
        let Some(device) = app.config.device_mut(&id) else {
            return;
        };
        let result = draft.save_to_profile(device);
        let ok = result.is_ok();
        self.mutation(app, result);
        if ok && !app.save_failed {
            if let Some(key) = self.context(app) {
                self.profiles.remove(&key);
            }
            // Saving does not cancel an explicitly selected polling change.
        }
    }
}

impl super::GloSpaceApp {
    /// Called only after the whole captured plan succeeds on the original connection.
    /// Use the submitted indices even if a physical switch changed the visible editor.
    pub(in crate::app) fn persist_submission(
        &mut self,
        id: &str,
        sent: crate::app::state::Submission,
    ) -> Result<(), String> {
        let crate::app::state::Submission {
            profile: p,
            layer: l,
            mut preset,
            from_profile,
        } = sent;
        let expected = self
            .saved_config
            .as_ref()
            .ok_or("Configuration unavailable")?;
        let mut next = self.config.clone();
        let device = next.device_mut(id).ok_or("Device settings unavailable")?;
        preset.record_applied(device, p, l)?;
        // A profile draft also describes which groups should be omitted next
        // time. Applying a library patch never excludes unrelated groups.
        if from_profile && preset.kind == super::PresetKind::Performance {
            let layer = &mut device.profiles[p].layers[l];
            layer.omit_travel = preset.performance.is_none();
            layer.omit_latency = preset.input_latency_ms.is_none();
        }
        let profile = &device.profiles[p];
        let mut baseline = Preset::workspace_draft(preset.kind, profile, l)?;
        baseline.polling_rate_hz = None;
        let key = (id.to_owned(), p, l);
        let editor = match preset.kind {
            super::PresetKind::Lighting => &mut self.lighting_preset_editor,
            super::PresetKind::Mapping => return Err(glospace_core::mapping::BLOCKED.into()),
            super::PresetKind::Performance => &mut self.preset_editor,
        };
        // Do not write a changed file or lose the editable draft on a save conflict.
        if next != *expected {
            next.save_if_unchanged(&self.config_path, expected)?;
        }
        self.saved_config = Some(next.clone());
        self.config = next;
        self.save_after = None;
        self.save_failed = false;
        if let Some(rate) = preset.polling_rate_hz.take() {
            let rate_key = (key.0.clone(), p);
            if editor.rates.get(&rate_key) == Some(&rate) {
                editor.rates.remove(&rate_key);
            }
        }
        if editor
            .profiles
            .get(&key)
            .is_some_and(|draft| equivalent(draft, &baseline) || (from_profile && draft == &preset))
        {
            editor.profiles.remove(&key);
        }
        Ok(())
    }
}
