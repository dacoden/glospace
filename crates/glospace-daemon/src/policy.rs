// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
#[cfg(test)]
use glospace_core::HardwareOperation;

// Historical lighting fixtures also exercise the same transition filter.
#[cfg(test)]
#[derive(Clone, Debug, PartialEq)]
pub struct Selection {
    pub profile: u8,
    pub layer: u8,
    pub lighting: Vec<HardwareOperation>,
}

/// Two confirmed observations per transition; at most one attempt per change.
/// No timer-driven reassertion, even if hardware brightness was changed manually.
pub struct Policy<T> {
    settled: Option<T>,
    candidate: Option<T>,
    apply_initial: bool,
}

impl<T: PartialEq> Policy<T> {
    pub fn new(apply_initial: bool) -> Self {
        Self {
            settled: None,
            candidate: None,
            apply_initial,
        }
    }

    #[cfg(test)]
    pub fn settled(&self) -> Option<T>
    where
        T: Copy,
    {
        self.settled
    }

    pub fn needs_confirmation(&self) -> bool {
        self.candidate.is_some()
    }

    pub fn observe(&mut self, selection: T) -> bool {
        if self.settled.as_ref() == Some(&selection) {
            self.candidate = None;
            return false;
        }
        if self.candidate.as_ref() != Some(&selection) {
            self.candidate = Some(selection);
            return false;
        }
        let should_apply = self.settled.is_some() || self.apply_initial;
        self.settled = Some(selection);
        self.candidate = None;
        should_apply
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preset_edits_and_mapping_switches_do_not_schedule_lighting_writes() {
        use glospace_core::{
            backend::lighting_state_operations,
            model::{AppConfig, KeyboardLayout},
        };
        let mut config = AppConfig::default();
        config.ensure_device("fixture", KeyboardLayout::Iso);
        let selection = |config: &AppConfig| Selection {
            profile: 0,
            layer: 0,
            lighting: lighting_state_operations(&config.devices["fixture"].profiles[0]).unwrap(),
        };
        let original = config.devices.clone();
        let mut policy = Policy::new(false);
        assert!(!policy.observe(selection(&config)));
        assert!(!policy.observe(selection(&config)));
        for id in ["fps", "typing", "moba", "gaming"] {
            config.assign_preset("fixture", 0, id, 0).unwrap();
            config.rename_preset(id, "Edited").unwrap();
            assert_eq!(config.assigned_preset("fixture", 0, 0).unwrap().0, id);
            assert!(config.assigned_preset("fixture", 0, 1).is_none());
            for _ in 0..100 {
                assert!(!policy.observe(selection(&config)));
            }
        }
        config.unassign_preset("fixture", 0).unwrap();
        assert!(!policy.observe(selection(&config)));
        assert_eq!(config.devices, original);
    }
    fn selection(profile: u8) -> Selection {
        Selection {
            profile,
            layer: 0,
            lighting: vec![],
        }
    }
    #[test]
    fn baseline_bounce_and_failed_attempt_are_not_reapplied() {
        let mut policy = Policy::new(false);
        assert!(!policy.observe(selection(0)));
        assert!(!policy.observe(selection(0)));
        assert!(!policy.observe(selection(1)));
        assert!(!policy.observe(selection(0))); // bounce cancels pending change
        assert!(!policy.observe(selection(1)));
        assert!(policy.observe(selection(1)));
        for _ in 0..100 {
            assert!(!policy.observe(selection(1)));
        }
    }
    #[test]
    fn config_and_layer_changes_apply_once_after_confirmation() {
        let mut policy = Policy::new(true);
        assert!(!policy.observe(selection(0)));
        assert!(policy.observe(selection(0)));
        let mut changed = selection(0);
        changed.layer = 1;
        assert!(!policy.observe(changed.clone()));
        assert!(policy.observe(changed.clone()));
        changed.lighting.push(HardwareOperation::SetLighting {
            red: 1,
            green: 2,
            blue: 3,
            brightness_percent: 4,
        });
        assert!(!policy.observe(changed.clone()));
        assert!(policy.observe(changed.clone()));
        assert!(!policy.observe(changed));
    }
    #[test]
    fn foreground_or_resume_reset_baselines_without_writes() {
        let mut policy = Policy::new(false);
        assert!(!policy.observe(selection(2)));
        assert!(!policy.observe(selection(2)));
    }

    #[test]
    fn saved_layout_changes_remap_keys_but_identical_output_is_not_rewritten() {
        use glospace_core::{
            backend::lighting_state_operations,
            model::{KeyboardLayout, LightingChoice, LightingMode, ProfileSettings},
        };
        let mut profile = ProfileSettings::default();
        profile.lighting.mode = LightingMode::PerKey;
        profile
            .lighting
            .per_key
            .insert("Enter".into(), LightingChoice::default());
        let mut current = selection(0);
        current.lighting = lighting_state_operations(&profile).unwrap();
        let mut policy = Policy::new(false);
        assert!(!policy.observe(current.clone()));
        assert!(!policy.observe(current.clone()));
        profile.layout = KeyboardLayout::Ansi;
        current.lighting = lighting_state_operations(&profile).unwrap();
        assert!(!policy.observe(current.clone()));
        assert!(policy.observe(current.clone()));
        assert!(!policy.observe(current));
    }

    #[test]
    fn rapid_changes_apply_only_the_final_confirmed_selection() {
        let mut policy = Policy::new(false);
        assert!(!policy.observe(selection(0)));
        assert!(!policy.observe(selection(0)));
        for profile in [1, 2, 1, 0, 2, 1] {
            assert!(!policy.observe(selection(profile)));
        }
        assert!(policy.observe(selection(1)));
        for _ in 0..10_000 {
            assert!(!policy.observe(selection(1)));
        }
    }

    #[test]
    fn reversible_solid_color_plan_applies_once_each_way_without_other_features() {
        use glospace_core::{backend::lighting_state_operations, model::ProfileSettings};
        let mut saved = ProfileSettings::default();
        saved.lighting.palette.color = [0, 203, 255];
        saved.lighting.palette.brightness = 40;
        let original = Selection {
            profile: 0,
            layer: 0,
            lighting: lighting_state_operations(&saved).unwrap(),
        };
        let mut policy = Policy::new(false);
        assert!(!policy.observe(original.clone()));
        assert!(!policy.observe(original.clone()));
        // Unrelated edits must not cause lighting writes.
        saved.name = "Renamed".into();
        saved.layers[0].actuation_mm = 2.0;
        assert_eq!(
            original.lighting,
            lighting_state_operations(&saved).unwrap()
        );
        saved.lighting.palette.color = [255, 0, 255];
        let temporary = Selection {
            lighting: lighting_state_operations(&saved).unwrap(),
            ..original.clone()
        };
        let mut writes = Vec::new();
        for target in [temporary, original.clone()] {
            for _ in 0..100 {
                if policy.observe(target.clone()) {
                    writes.extend(target.lighting.clone());
                }
            }
        }
        assert_eq!(writes.len(), 2);
        assert_eq!(writes.last(), original.lighting.first());
        assert!(writes.iter().all(|operation| matches!(
            operation,
            HardwareOperation::SetLighting {
                brightness_percent: 40,
                ..
            }
        )));
    }
}
