// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
//! Context-aware planning. The packet builders remain in presets/mapping.
//! Dependencies describe evidence needed, never permission to execute a binding.
use crate::{
    macros::{planning, MacroId, Slot},
    mapping::{self, advanced::he_conflicts, Action, Bindings},
    model::{
        AppConfig, BaseBrightness, KeyboardLayout, LayerSettings, LightingTarget, ProfileSettings,
    },
    presets::{preset_plan, preset_target_matches, Preset, PresetKind, PresetPlan},
    HardwareOperation as Op,
};
use std::collections::BTreeSet;

pub type Pair = (u8, u8);

/// Classify the entire validated sequence, never a display name, prefix
/// or one member of a composition. The caller still owns target validation.
pub fn shared_solid(ops: &[Op]) -> Result<Option<glospace_protocol::solid::SharedSolid>, String> {
    let [Op::SetZoneLighting {
        target: LightingTarget::Keybed,
        red,
        green,
        blue,
        brightness_percent,
    }] = ops
    else {
        return Ok(None);
    };
    if *brightness_percent == 0 || *red.max(green).max(blue) < crate::shared_solid::VISIBLE {
        return Err(crate::shared_solid::DARK.into());
    }
    glospace_protocol::solid::SharedSolid::new([*red, *green, *blue], *brightness_percent)
        .map(Some)
        .map_err(|e| e.to_string())
}

/// Global macro content first, then a verified ordinary baseline at the
/// selected pair, sparse record patches, and only then active HE activation.
#[derive(Debug, PartialEq, Eq)]
pub enum Dependency {
    VerifyGlobalMacro(MacroId),
    RequireOrdinary(String),
    RetirePreviousMode(String),
    VerifyBank(String, u8),
    VerifyActivation(String),
}

pub struct Plan {
    proposal: PresetPlan,
    dependencies: Vec<Dependency>,
    conflicts: Vec<String>,
}

impl Plan {
    pub fn dependencies(&self) -> &[Dependency] {
        &self.dependencies
    }

    pub fn descriptions(&self) -> Vec<String> {
        let mut lines = self.proposal.descriptions();
        lines.extend(self.conflicts.iter().cloned());
        for step in &self.dependencies {
            match step {
                Dependency::VerifyGlobalMacro(id) => lines.push(format!(
                    "Macro {id} needs verified global content and ownership before referencing it. No device slot assumed."
                )),
                Dependency::RetirePreviousMode(key) => lines.push(format!(
                    "{key} needs a verified release and restoration of previous banks and HE fields before replacement."
                )),
                _ => {}
            }
        }
        lines
    }

    pub fn into_manual(self) -> Result<Vec<Op>, String> {
        let ops = self.proposal.into_operations()?;
        if let Some(reason) = self.conflicts.first() {
            return Err(reason.clone());
        }
        for op in &ops {
            op.validate()?;
        }
        Ok(ops)
    }
}

pub struct Planner<'a> {
    config: &'a AppConfig,
    id: &'a str,
    pair: Pair,
    saved: Option<(&'a ProfileSettings, &'a LayerSettings)>,
}

impl<'a> Planner<'a> {
    pub fn new(config: &'a AppConfig, id: &'a str, pair: Pair) -> Result<Self, String> {
        if id.is_empty()
            || pair.0 >= 3
            || pair.1 >= 3
            || config.version != crate::model::CONFIG_VERSION
        {
            return Err("Invalid configuration or target".into());
        }
        let saved = if let Some(device) = config.device(id) {
            let profile = device
                .profiles
                .get(pair.0 as usize)
                .ok_or("Missing profile")?;
            let layer = profile.layers.get(pair.1 as usize).ok_or("Missing layer")?;
            Some((profile, layer))
        } else {
            None // explicit drafts on a new device have no saved history
        };
        Ok(Self {
            config,
            id,
            pair,
            saved,
        })
    }

    pub fn review(&self, draft: &Preset) -> Result<Plan, String> {
        let proposal = preset_plan(draft, self.pair.0, self.pair.1)?;
        let mut dependencies = Vec::new();
        let mut conflicts = Vec::new();
        if let Some((profile, layer)) = self.saved {
            if profile.layout != draft.layout {
                conflicts.push("Match the profile and preset layouts.".into());
            }
            if draft.kind == PresetKind::Mapping {
                // A library patch cannot erase other bindings or overwrite opaque records.
                mapping::merge(&layer.bindings, &draft.bindings)?;
                let saved = Preset::workspace_draft(
                    PresetKind::Performance,
                    profile,
                    self.pair.1 as usize,
                )?;
                for (key, conflict) in he_conflicts(&draft.bindings, saved.performance.as_ref()) {
                    conflicts.push(format!(
                        "{key} · Saved context overlap. {}",
                        conflict.detail()
                    ));
                }
            } else if let PresetPlan::Operations(ops) = &proposal {
                if let Err(error) = protect_bindings(&layer.bindings, profile.layout, ops) {
                    conflicts.push(error);
                }
            }
        }
        if let PresetPlan::Mapping(plan) = &proposal {
            self.config.check_references(&draft.bindings)?;
            let ids: BTreeSet<_> = plan
                .changes
                .iter()
                .filter_map(|c| match c.action {
                    Action::Macro { id, .. } => Some(id),
                    _ => None,
                })
                .collect();
            for id in ids {
                self.config.macros[&id].encode()?;
                dependencies.push(Dependency::VerifyGlobalMacro(id));
            }
            for change in &plan.changes {
                let key = &change.key;
                if let Some(old) = self.saved.and_then(|(_, l)| l.bindings.get(key)) {
                    if *old != change.action && is_advanced(*old) {
                        dependencies.push(Dependency::RetirePreviousMode(key.clone()));
                    }
                }
                dependencies.push(Dependency::RequireOrdinary(key.clone()));
                if let Some(bundle) = change.action.plan_for(draft.layout, key)? {
                    for (bank, _) in bundle.patches() {
                        dependencies.push(Dependency::VerifyBank(key.clone(), bank));
                    }
                    dependencies.push(Dependency::VerifyActivation(key.clone()));
                } else {
                    dependencies.push(Dependency::VerifyBank(key.clone(), 0));
                }
            }
        }
        Ok(Plan {
            proposal,
            dependencies,
            conflicts,
        })
    }

    /// Whole-device reference inventory excludes library-only bindings and
    /// other keyboards. No vacancy may be inferred from local configuration.
    pub fn macro_dependencies(&self, vacant: BTreeSet<Slot>) -> Result<planning::Plan, String> {
        let device = self.config.device(self.id).ok_or("Unknown device")?;
        let mut contexts = Vec::new();
        for (p, profile) in device.profiles.iter().enumerate() {
            for (l, layer) in profile.layers.iter().enumerate() {
                if !layer.bindings.is_empty() {
                    if profile.layout != KeyboardLayout::Iso || p >= 3 || l >= 3 {
                        return Err("Unsupported mapping context".into());
                    }
                    contexts.push((p as u8, l as u8, &layer.bindings));
                }
            }
        }
        planning::Plan::new(&self.config.macros, &contexts, vacant)
    }

    /// The saved editor view can contain inherited defaults. It is not a
    /// device snapshot. Only explicit fields qualify for recall below.
    pub fn saved(&self, kind: PresetKind) -> Result<Plan, String> {
        let (profile, _) = self.saved.ok_or("No saved device context")?;
        let mut draft = Preset::workspace_draft(kind, profile, self.pair.1 as usize)?;
        if kind == PresetKind::Performance && !profile.polling_selected {
            draft.polling_rate_hz = None;
        }
        self.review(&draft)
    }

    pub fn check_manual(&self, ops: &[Op]) -> Result<(), String> {
        if !preset_target_matches(ops, self.pair, self.pair) {
            return Err("Inconsistent operation target".into());
        }
        for op in ops {
            op.validate()?;
        }
        if let Some((profile, layer)) = self.saved {
            if profile.layout != KeyboardLayout::Iso {
                return Err("Expected wired ISO settings".into());
            }
            protect_bindings(&layer.bindings, profile.layout, ops)?;
        }
        Ok(())
    }

    fn preserving_base(&self) -> Option<Op> {
        let (profile, layer) = self.saved?;
        layer.lighting.as_ref()?;
        if profile.layout != KeyboardLayout::Iso {
            return None;
        }
        let mut ops = self.saved(PresetKind::Lighting).ok()?.into_manual().ok()?;
        match ops.as_mut_slice() {
            [Op::SetZoneLighting {
                target: LightingTarget::Keybed,
                brightness_percent,
                ..
            }] => {
                *brightness_percent =
                    BaseBrightness::from_core(*brightness_percent).ok()?.level() * 5;
            }
            [Op::SetLinkedBreathing(_)
            | Op::SetWaveLighting(_)
            | Op::SetPatternLighting(_)
            | Op::SetReactiveLighting(_)
            | Op::SetBuiltinLighting(_)] => {}
            _ => return None,
        }
        ops.pop()
    }

    // Require one preserving custom-color base. No guessed defaults, tables,
    // palette placeholders, clear operations or independently staged zones.
    fn custom_fields(&self) -> Option<[u8; 7]> {
        let payload = match self.preserving_base()? {
            Op::SetZoneLighting {
                target: LightingTarget::Keybed,
                red,
                green,
                blue,
                brightness_percent,
            } => {
                return glospace_protocol::solid_lighting_fields(
                    [red, green, blue],
                    brightness_percent,
                )
                .ok()
            }
            Op::SetLinkedBreathing(effect) => effect.payload(),
            Op::SetWaveLighting(effect) => effect.keybed_payload(),
            Op::SetPatternLighting(effect) => effect.keybed_payload(),
            Op::SetReactiveLighting(effect) => effect.keybed_payload(),
            _ => return None,
        };
        payload[1..8].try_into().ok()
    }

    /// Offline contrast only. Requires independently qualified raw base fields
    /// either side of one profile switch. No reader or sender is implied.
    pub fn profile_rgb_mismatch(
        &self,
        previous: Pair,
        before: [u8; 7],
        after: [u8; 7],
    ) -> Option<Recall> {
        if previous.0 == self.pair.0 || previous.1 != self.pair.1 {
            return None;
        }
        let source = Self::new(self.config, self.id, previous)
            .ok()?
            .custom_fields()?;
        let target = self.custom_fields()?;
        // A distinct native speed/level is a witness against an unchanged
        // buffer. Equal or quantized-equal settings cannot supply this check.
        // RF 95d8/9638 treats pure white specially. Exclude ambiguous values.
        if before != source
            || source[0] != target[0]
            || source[1..3] == target[1..3]
            || [source, target]
                .iter()
                .any(|f| f[2] == 0 || f[4..] == [255; 3] || f[4..] == [0; 3])
        {
            return None;
        }
        (after[..4] == target[..4] && after[4..] == source[4..] && after != target)
            .then_some(Recall::ProfileRgb)
    }

    /// Compare effective operations after native recall. A fresh observation
    /// must come from the caller. Never treat an old desired value as readback.
    pub fn recall(&self, previous: Pair, observed: Option<&Op>) -> Option<Recall> {
        let old = Self::new(self.config, self.id, previous).ok()?;
        let (profile, _) = self.saved?;
        if profile.layout != KeyboardLayout::Iso
            || old.saved?.0.layout != KeyboardLayout::Iso
            || previous == self.pair
        {
            return None;
        }
        if self.pair.0 != previous.0 {
            let Op::SetPollingRate {
                profile: p,
                rate_hz,
            } = observed?
            else {
                return None;
            };
            if !profile.polling_selected || *p != self.pair.0 || *rate_hz == profile.polling_rate_hz
            {
                return None;
            }
            observed?.validate().ok()?;
            let desired = Op::SetPollingRate {
                profile: *p,
                rate_hz: profile.polling_rate_hz,
            };
            self.check_manual(&[desired]).ok()?;
            return Some(Recall::ProfileRate);
        }
        let desired = self.preserving_base()?;
        let mut actual = observed?.clone();
        if let Op::SetZoneLighting {
            target: LightingTarget::Keybed,
            brightness_percent,
            ..
        } = &mut actual
        {
            *brightness_percent = BaseBrightness::from_core(*brightness_percent).ok()?.level() * 5;
        }
        actual.validate().ok()?;
        // Unexpected third values could be intentional changes by another writer.
        (old.preserving_base()? == actual && actual != desired).then_some(Recall::LayerBase)
    }
}

/// Category only. No conversion into a sender or a full profile replay.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Recall {
    LayerBase,
    ProfileRgb,
    ProfileRate,
}

fn is_advanced(action: Action) -> bool {
    matches!(
        action,
        Action::ModTap { .. } | Action::Toggle { .. } | Action::Dks { .. }
    )
}

/// Apply to raw, selective and legacy jobs alike. Never silently omit a
/// requested operation or substitute a global write for a partial edit.
pub(crate) fn protect_bindings(
    bindings: &Bindings,
    layout: KeyboardLayout,
    ops: &[Op],
) -> Result<(), String> {
    for op in ops {
        let (slot, rapid) = match op {
            Op::SetActuation {
                physical_key_id, ..
            } => (*physical_key_id, false),
            Op::SetRapidTrigger {
                physical_key_id, ..
            } => (*physical_key_id, true),
            _ => continue,
        };
        for (key, action) in bindings {
            if !is_advanced(*action) && !matches!(action, Action::Opaque { .. }) {
                continue;
            }
            if slot.is_some() && mapping::source(layout, key) != slot {
                continue;
            }
            let why = if slot.is_some() {
                "would replace its HE mode"
            } else if rapid && matches!(action, Action::Dks { .. }) {
                "could enable DKS Rapid Trigger"
            } else {
                "shares travel and deadzone fields"
            };
            return Err(format!("{key} has a protected binding. This change {why}. Exclude the key or resolve its saved mapping first."));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        macros::{Event, Mode, Sequence},
        mapping::advanced::Stroke,
        model::KeyboardLayout::Iso,
    };
    const TAP: Action = Action::ModTap {
        tap: 4,
        hold: 225,
        timeout_ms: 200,
    };

    #[test]
    fn shared_rgb_requires_only_the_previous_color_to_survive_native_recall() {
        use crate::presets::{Color, PresetLighting::*};
        let pulse = |rgb, brightness, speed| LinkedBreathing {
            color: Color { rgb, brightness },
            speed,
        };
        let mut cfg = AppConfig::default();
        let profiles = &mut cfg.ensure_device("board", Iso).profiles;
        profiles[0].layers[0].lighting = Some(pulse([10, 20, 30], 41, 74));
        profiles[0].layers[1].lighting = profiles[0].layers[0].lighting.clone();
        profiles[1].layers[0].lighting = Some(pulse([40, 50, 60], 80, 20));
        let source = [6, 5, 9, 9, 10, 20, 30];
        let retained = [6, 16, 16, 9, 10, 20, 30];
        let target = [6, 16, 16, 9, 40, 50, 60];
        let assess = |cfg: &AppConfig, from, before, after| {
            Planner::new(cfg, "board", (1, 0))
                .unwrap()
                .profile_rgb_mismatch(from, before, after)
        };
        let a = (0, 0);
        assert_eq!(assess(&cfg, a, source, retained), Some(Recall::ProfileRgb));
        assert_eq!(assess(&cfg, a, source, target), None);
        assert_eq!(assess(&cfg, a, source, source), None);
        for i in 0..7 {
            let mut other = retained;
            other[i] ^= 1;
            assert_eq!(assess(&cfg, a, source, other), None);
            let mut stale = source;
            stale[i] ^= 1;
            assert_eq!(assess(&cfg, a, stale, retained), None);
        }
        for from in [(1, 0), (0, 1), (2, 0), (3, 0)] {
            assert_eq!(assess(&cfg, from, source, retained), None);
        }
        for excluded in [
            None,
            Some(pulse([40, 50, 60], 45, 75)), // same effective steps
            Some(pulse([255; 3], 80, 20)),
            Some(pulse([0; 3], 80, 20)),
            Some(pulse([10, 20, 30], 80, 20)),
            Some(Wave1 {
                color: Color {
                    rgb: [40, 50, 60],
                    brightness: 80,
                },
                speed: 20,
            }),
            Some(Rainbow {
                brightness: 80,
                speed: 20,
            }),
            Some(Solid {
                color: Color {
                    rgb: [40, 50, 60],
                    brightness: 80,
                },
            }),
        ] {
            cfg.device_mut("board").unwrap().profiles[1].layers[0].lighting = excluded;
            assert_eq!(assess(&cfg, a, source, retained), None);
            assert_eq!(assess(&cfg, a, source, source), None);
            assert_eq!(assess(&cfg, a, source, [2, 16, 16, 9, 10, 20, 30]), None);
        }
    }

    #[test]
    fn one_saved_macro_is_resolved_across_pairs_before_sparse_activation() {
        use Dependency::*;
        let mut config = AppConfig::default();
        let id = MacroId::fresh();
        let action = Action::Macro {
            id,
            mode: Mode::Held,
        };
        let board = config.ensure_device("board", Iso);
        board.layer_mut().bindings.insert("KeyW".into(), TAP);
        board.layer_mut().bindings.insert("KeyA".into(), action);
        board.profiles[2].layers[1]
            .bindings
            .insert("KeyB".into(), action);
        let mut draft = Preset::workspace_draft(PresetKind::Mapping, board.profile(), 0).unwrap();
        draft.bindings.insert(
            "KeyW".into(),
            Action::Dks {
                threshold_hundredths: 155,
                stages: [
                    Some(Stroke {
                        usage: 4,
                        continuous: false,
                    }),
                    None,
                    None,
                    Some(Stroke {
                        usage: 5,
                        continuous: false,
                    }),
                ],
            },
        );
        assert!(Planner::new(&config, "board", (0, 0))
            .unwrap()
            .review(&draft)
            .is_err());
        config.macros.insert(
            id,
            Sequence {
                name: "Tap".into(),
                events: [true, false]
                    .map(|press| Event {
                        input: Action::decode([0, 0, 44, 0]),
                        press,
                        delay_ms: 25,
                    })
                    .into(),
            },
        );
        let planner = Planner::new(&config, "board", (0, 0)).unwrap();
        let review = planner.review(&draft).unwrap();
        let key = "KeyW".to_owned();
        assert_eq!(
            review.dependencies(),
            &[
                VerifyGlobalMacro(id),
                RequireOrdinary("KeyA".into()),
                VerifyBank("KeyA".into(), 0),
                RetirePreviousMode(key.clone()),
                RequireOrdinary(key.clone()),
                VerifyBank(key.clone(), 0),
                VerifyBank(key.clone(), 3),
                VerifyActivation(key)
            ]
        );
        assert!(review.into_manual().is_err());
        assert_eq!(config.devices["board"].layer().bindings["KeyW"], TAP);
        assert!(planner.macro_dependencies(Default::default()).is_err());
        let slot = Slot::candidate(4).unwrap();
        let macros = planner.macro_dependencies([slot].into()).unwrap();
        assert!(matches!(
            macros.steps(),
            [
                planning::Step::Page(_, 0),
                planning::Step::Verify(_),
                planning::Step::Reference(..),
                planning::Step::Reference(..)
            ]
        ));
    }

    #[test]
    fn raw_and_preset_preflight_protect_the_same_switch_without_partial_fallback() {
        let mut config = AppConfig::default();
        config
            .ensure_device("board", Iso)
            .layer_mut()
            .bindings
            .insert("KeyW".into(), TAP);
        let planner = Planner::new(&config, "board", (0, 0)).unwrap();
        for name in ["fps", "typing"] {
            let draft = &config.presets[name];
            let ops = crate::presets::preset_operations(draft, 0, 0).unwrap();
            let reason = planner.check_manual(&ops).unwrap_err();
            assert!(reason.contains("KeyW"));
            assert_eq!(
                planner.review(draft).unwrap().into_manual().unwrap_err(),
                reason
            );
        }
        let mut draft = config.presets["fps"].clone();
        if let Some(crate::presets::PerformanceScope::PerKey { keys }) = &mut draft.performance {
            keys.remove("KeyW");
        }
        let ops = planner.review(&draft).unwrap().into_manual().unwrap();
        assert_eq!(ops.len(), 4);
        assert!(planner.check_manual(&ops).is_ok());
        let other = Planner::new(&config, "board", (0, 1)).unwrap();
        assert!(other.check_manual(&ops).is_err());
        assert!(other
            .review(&config.presets["fps"])
            .unwrap()
            .into_manual()
            .is_ok());
        assert!(planner
            .check_manual(&[Op::SetInputLatency { latency_ms: 2 }])
            .is_ok());
        assert!(planner
            .check_manual(&[Op::SetPollingRate {
                profile: 0,
                rate_hz: 1000
            }])
            .is_err());
    }
}

#[cfg(test)]
mod solid_tests {
    use super::*;
    #[test]
    fn exact_shape_only_no_clear_pairs_or_compositions() {
        let zone = |target, brightness_percent| Op::SetZoneLighting {
            target,
            red: 1,
            green: 2,
            blue: 0x40,
            brightness_percent,
        };
        let base = zone(LightingTarget::Keybed, 46);
        assert!(shared_solid(&[]).unwrap().is_none());
        assert!(shared_solid(&[zone(LightingTarget::Keybed, 101)]).is_err());
        assert_eq!(
            shared_solid(std::slice::from_ref(&base))
                .unwrap()
                .unwrap()
                .payload()[3],
            10
        );
        let other = [
            zone(LightingTarget::Both, 46),
            zone(LightingTarget::Side, 46),
            Op::SetLighting {
                red: 1,
                green: 2,
                blue: 3,
                brightness_percent: 46,
            },
            Op::SetPerKeyLighting { keys: vec![] },
            Op::SetInputLatency { latency_ms: 2 },
            Op::SetPollingRate {
                profile: 0,
                rate_hz: 2000,
            },
            Op::SetProfile {
                profile: 0,
                layer: 0,
            },
            Op::Reset,
            Op::CalibrateFull,
        ];
        for op in other {
            assert!(shared_solid(std::slice::from_ref(&op)).unwrap().is_none());
            assert!(shared_solid(&[base.clone(), op.clone()]).unwrap().is_none());
            assert!(shared_solid(&[op, base.clone()]).unwrap().is_none());
        }
        assert!(shared_solid(&[base.clone(), base]).unwrap().is_none());
    }
}
