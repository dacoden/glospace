// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::{
    keymap::keybed,
    macros::{MacroId, Mode as Playback},
    mapping::{Bindings, MappingPlan},
    model::{AppConfig, KeyboardLayout::Iso, CONFIG_VERSION},
    presets::{preset_operations, Preset, PresetKind},
};

const TAP: Action = Action::ModTap {
    tap: 4,
    hold: 225,
    timeout_ms: 201,
};
const TOGGLE: Action = Action::Toggle {
    usage: 6,
    style: ToggleStyle::Retrigger,
};

fn draft() -> Preset {
    let mut p = Preset::empty("Advanced", Iso);
    p.kind = PresetKind::Mapping;
    p.bindings.insert("KeyA".into(), TAP);
    p.bindings.insert("F12".into(), TOGGLE);
    p
}

#[test]
fn validated_sources_order_and_effective_decode() {
    let mut bases = std::collections::BTreeSet::new();
    for (key, _) in keybed(Iso) {
        if matches!(key, "Fn" | "MetaLeft" | "BackslashLeft" | "Hashtag") {
            assert!(TOGGLE.plan_for(Iso, key).is_err());
        } else {
            let b = TOGGLE.plan_for(Iso, key).unwrap().unwrap();
            assert!(bases.insert(b.banks[1]));
            assert_eq!(Action::decode_advanced(key, &b), Some(TOGGLE));
        }
    }
    assert_eq!(bases.len(), 77);
    let b = TOGGLE.plan_for(Iso, "F12").unwrap().unwrap();
    assert_eq!(b.banks, [[0, 0, 6, 0], [0, 0, 69, 0], [0; 4], [0; 4]]);
    assert_eq!(Action::decode_advanced("KeyA", &b), None);
    let mut b = TAP.plan_for(Iso, "KeyA").unwrap().unwrap();
    assert_eq!(b.banks, [[0, 0, 225, 0], [0, 0, 4, 0], [0; 4], [0; 4]]);
    assert_eq!(
        Action::decode_advanced("KeyA", &b),
        Some(Action::ModTap {
            tap: 4,
            hold: 225,
            timeout_ms: 210
        })
    );
    b.banks[3] = [9, 1, 7, 0];
    assert!(Action::decode_advanced("KeyA", &b).is_none());
    assert_eq!(b.banks[3], [9, 1, 7, 0]);
    for usage in 0..=u8::MAX {
        let a = Action::ModTap {
            tap: usage,
            hold: 224,
            timeout_ms: 10,
        };
        assert_eq!(
            a.plan_for(Iso, "KeyQ").is_ok(),
            choices().any(|(u, _)| u == usage)
        );
    }
    assert_eq!(TOGGLE.encode(), None);
    assert!(TAP.plan_for(KeyboardLayout::Ansi, "KeyQ").is_err());
    assert!(TAP.plan_for(Iso, "Fn").is_err());
}

#[test]
fn all_banks_before_mode_and_no_wrong_target_or_neighbor_loss() {
    use Observation::*;
    let p = draft();
    assert!(preset_operations(&p, 1, 2).is_err());
    let plan = MappingPlan::new(Iso, &p.bindings, 1, 2).unwrap();
    let debug = plan.descriptions().join(" ");
    assert!(debug.contains("105 ticks") && debug.contains("mode 5"));
    let c = &plan.changes[0];
    let pos = Position::new(1, 2, 0, 9).unwrap();
    let stale = Position::new(1, 0, 0, 9).unwrap();
    assert_eq!(c.position, pos);
    let bundle = c.advanced.unwrap();
    let mut pages = BTreeMap::new();
    let mut trace = vec![];
    for i in 0..4 {
        let at = pos.in_bank(i).unwrap();
        let mut page = [0xab; 64];
        let offset = at.byte_offset();
        let original = if i == 0 { [0, 0, 4, 0] } else { [0; 4] };
        page[offset..offset + 4].copy_from_slice(&original);
        pages.insert(at.page, page);
        page[offset..offset + 4].copy_from_slice(&bundle.banks[usize::from(i)]);
        trace.push(Bank {
            active: pos,
            at,
            page,
        });
    }
    trace.push(ModeSent {
        active: pos,
        report: bundle.mode.activation(pos).unwrap(),
    });
    let check = |obs: &[Observation]| c.assess_advanced(Some(pos), &pages, obs).unwrap();
    for n in 0..5 {
        let partial = check(&trace[..n]);
        assert_eq!(partial.matched_banks, n);
        assert!(!partial.mode_sent);
        let mut broken = trace.clone();
        broken[n] = Failed;
        assert!(check(&broken).failed && !check(&broken).mode_sent);
    }
    assert_eq!(
        check(&trace),
        Progress {
            matched_banks: 4,
            mode_sent: true,
            failed: false
        }
    );
    assert!(check(&[trace[4]]).failed);
    assert!(check(&[trace[1]]).failed);
    let mut changed = trace.clone();
    if let Bank { page, .. } = &mut changed[1] {
        page[32] ^= 1;
    }
    assert_eq!(check(&changed).matched_banks, 1);
    assert!(check(&changed).failed);
    for o in 0..5 {
        let mut wrong = trace.clone();
        match &mut wrong[o] {
            Bank { active, .. } | ModeSent { active, .. } => *active = stale,
            _ => unreachable!(),
        }
        assert!(check(&wrong).failed && !check(&wrong).mode_sent);
    }
    for target in [None, Some(stale)] {
        assert!(c.assess_advanced(target, &pages, &trace).is_err());
    }
    assert!(plan.compare(&pages).is_err());
    let other = pos.in_bank(1).unwrap();
    pages.get_mut(&other.page).unwrap()[pos.byte_offset()] = 9;
    assert!(c.assess_advanced(Some(pos), &pages, &[]).is_err());
    pages.remove(&other.page);
    assert!(c.assess_advanced(Some(pos), &pages, &[]).is_err());
}

#[test]
fn version_seven_presets_layers_and_bad_references() {
    let mut cfg = AppConfig::default();
    let p = draft();
    let json = p.to_json().unwrap();
    assert_eq!(Preset::from_json(&json).unwrap(), p);
    for bad in [
        json.replace("201", "1001"),
        json.replace("mod_tap", "future_action"),
        json.replace("retrigger", "unknown"),
        json.replace("201", "65536"),
    ] {
        assert!(Preset::from_json(&bad).is_err());
    }
    let mut missing = p.clone();
    missing.bindings.insert(
        "KeyQ".into(),
        Action::Macro {
            id: MacroId::fresh(),
            mode: Playback::Once,
        },
    );
    assert!(cfg.insert_preset("bad", missing).is_err());
    cfg.insert_preset("combo", p.clone()).unwrap();
    let board = cfg.ensure_device("board", Iso);
    let opaque = Action::Opaque {
        bytes: [9, 1, 7, 0],
    };
    let mut base = Bindings::new();
    base.insert("KeyQ".into(), opaque);
    board.profiles[2].layers[1].bindings = super::super::merge(&base, &p.bindings).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.json");
    cfg.save(&path).unwrap();
    let mut fresh = AppConfig::load(&path).unwrap();
    assert_eq!(fresh, cfg);
    assert_eq!(CONFIG_VERSION, 7);
    let profiles = &mut fresh.devices.get_mut("board").unwrap().profiles;
    assert_eq!(profiles[2].layers[1].bindings["KeyQ"], opaque);
    assert!(profiles[2].layers[0].bindings.is_empty());
    profiles[2].layers[1].bindings.remove("KeyA");
    assert_eq!(fresh.presets["combo"], p);
    let invalid = std::fs::read_to_string(&path)
        .unwrap()
        .replace("mod_tap", "future_action");
    std::fs::write(&path, &invalid).unwrap();
    assert!(fresh.save(&path).is_err());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), invalid);
}

#[test]
fn standard_two_modifiers_are_ordered_and_never_implicit_advanced_or_macro_actions() {
    use crate::mapping::Modifier;
    for first in Modifier::ALL {
        for second in Modifier::ALL {
            let action = Action::Chord {
                first,
                second,
                usage: 10,
            };
            if first == second {
                assert!(action.encode().is_none());
                continue;
            }
            let bytes = action.encode().unwrap();
            assert_eq!(Action::decode(bytes), action);
            let mut p = draft();
            p.bindings.insert("KeyG".into(), action);
            assert_eq!(Preset::from_json(&p.to_json().unwrap()).unwrap(), p);
            let mut invalid = p.clone();
            invalid
                .bindings
                .insert("KeyG".into(), Action::Opaque { bytes });
            assert!(super::super::merge(&invalid.bindings, &p.bindings).is_err());
        }
    }
    assert_eq!(
        Action::decode([0, 224, 225, 10]).label(),
        "Ctrl + Shift + G"
    );
    assert!(!crate::macros::inputs().any(|(a, _, _)| matches!(a, Action::Chord { .. })));
}

fn stroke(usage: u8, continuous: bool) -> Option<Stroke> {
    Some(Stroke { usage, continuous })
}

fn dynamic() -> Action {
    Action::Dks {
        threshold_hundredths: 155,
        stages: [stroke(4, true), None, stroke(6, false), stroke(7, false)],
    }
}

#[test]
fn dks_proposals_round_trip_and_preserve_unrecognized_combinations() {
    let a = dynamic();
    let bundle = a.plan_for(Iso, "KeyA").unwrap().unwrap();
    assert_eq!(
        bundle.banks,
        [[0, 0, 4, 0], [0; 4], [0, 0, 6, 0], [0, 0, 7, 0]]
    );
    let effective = Action::decode_advanced("KeyA", &bundle).unwrap();
    assert!(matches!(
        effective,
        Action::Dks {
            threshold_hundredths: 160,
            ..
        }
    ));
    assert_eq!(effective.plan_for(Iso, "KeyA").unwrap(), Some(bundle));
    for i in 0..4 {
        let mut unknown = bundle;
        unknown.banks[i][3] = 251;
        assert!(Action::decode_advanced("KeyA", &unknown).is_none());
        assert_eq!(unknown.banks[i][3], 251);
    }
    assert!(a.encode().is_none());
    assert!(a.plan_for(Iso, "Fn").is_err());
    assert!(a.plan_for(KeyboardLayout::Ansi, "KeyA").is_err());
    let a = stroke(4, false);
    for stages in [
        [None, None, None, None],
        [None, None, a, None],
        [a, stroke(4, true), None, None],
        [a, None, None, stroke(6, true)],
        [stroke(227, false), None, None, None],
    ] {
        assert!(Action::Dks {
            threshold_hundredths: 100,
            stages
        }
        .plan_for(Iso, "KeyA")
        .is_err());
    }
}

#[test]
fn dks_sparse_dependency_order_requires_originals_and_stable_pair() {
    use Observation::*;
    let bindings = Bindings::from([("KeyA".into(), dynamic())]);
    let plan = MappingPlan::new(Iso, &bindings, 2, 1).unwrap();
    let change = &plan.changes[0];
    let pos = change.position;
    let bundle = change.advanced.unwrap();
    let mut pages = BTreeMap::new();
    for bank in 0..4 {
        let at = pos.in_bank(bank).unwrap();
        let mut page = [0xbd; 64];
        let original = if bank == 0 { [0, 0, 4, 0] } else { [0; 4] };
        page[at.byte_offset()..at.byte_offset() + 4].copy_from_slice(&original);
        pages.insert(at.page, page);
    }
    let before = pages.clone();
    let mut events = vec![];
    for (bank, bytes) in bundle.patches() {
        let at = pos.in_bank(bank).unwrap();
        let mut page = pages[&at.page];
        page[at.byte_offset()..at.byte_offset() + 4].copy_from_slice(&bytes);
        events.push(Bank {
            active: pos,
            at,
            page,
        });
    }
    events.push(ModeSent {
        active: pos,
        report: bundle.mode.activation(pos).unwrap(),
    });
    assert_eq!(events.len(), 4);
    let check = |obs: &[Observation]| change.assess_advanced(Some(pos), &pages, obs).unwrap();
    for i in 0..4 {
        assert!(!check(&events[..i]).mode_sent);
        let mut broken = events.clone();
        broken[i] = Failed;
        assert!(check(&broken).failed && !check(&broken).mode_sent);
        let mut stale = events.clone();
        if let Bank { active, .. } | ModeSent { active, .. } = &mut stale[i] {
            *active = Position::new(1, 1, 0, 9).unwrap();
        }
        assert!(check(&stale).failed && !check(&stale).mode_sent);
    }
    assert_eq!(
        check(&events),
        Progress {
            matched_banks: 3,
            mode_sent: true,
            failed: false
        }
    );
    if let Bank { page, .. } = &mut events[1] {
        page[40] ^= 1;
    }
    assert!(check(&events).failed);
    assert_eq!(pages, before);
    let skipped = pos.in_bank(1).unwrap();
    pages.get_mut(&skipped.page).unwrap()[pos.byte_offset() + 2] = 8;
    assert!(change.assess_advanced(Some(pos), &pages, &[]).is_err());
    pages.remove(&skipped.page);
    assert!(change.assess_advanced(Some(pos), &pages, &[]).is_err());
}

#[test]
fn dks_library_profile_and_shared_he_are_independent_intentions() {
    use crate::presets::{PerformanceScope, Trigger};
    let mut cfg = AppConfig::default();
    let mut p = draft();
    p.bindings.insert("KeyW".into(), dynamic());
    let json = p.to_json().unwrap();
    assert_eq!(Preset::from_json(&json).unwrap(), p);
    for invalid in [
        json.replace("155", "251"),
        json.replace("dks", "unknown"),
        json.replace("continuous", "unknown"),
    ] {
        assert!(Preset::from_json(&invalid).is_err());
    }
    cfg.insert_preset("dks", p.clone()).unwrap();
    let device = cfg.ensure_device("board", Iso);
    let before = device.layer().clone();
    p.save_to_profile(device).unwrap();
    let mut after = device.layer().clone();
    let bindings = std::mem::take(&mut after.bindings);
    assert_eq!(before, after);
    assert_eq!(bindings, p.bindings);
    assert!(p.record_applied(device, 0, 0).is_err());
    assert!(preset_operations(&p, 0, 0).is_err());
    assert!(crate::full_profile_operations(device).is_err());
    let mut settings = crate::presets::Performance::from(&before.global_settings());
    let scope = PerformanceScope::All {
        settings: settings.clone(),
    };
    assert!(he_conflicts(&bindings, Some(&scope)).all(|(_, c)| c == HeConflict::SharedTravel));
    settings.rapid_trigger = Some(Trigger {
        press_mm: 0.2,
        release_mm: 0.3,
    });
    let scope = PerformanceScope::All {
        settings: settings.clone(),
    };
    assert!(he_conflicts(&bindings, Some(&scope))
        .any(|(k, c)| k == "KeyW" && c == HeConflict::EnableDksRapidTrigger));
    let scope = PerformanceScope::PerKey {
        keys: BTreeMap::from([("KeyW".into(), settings.clone()), ("KeyE".into(), settings)]),
    };
    assert_eq!(
        he_conflicts(&bindings, Some(&scope)).collect::<Vec<_>>(),
        [("KeyW", HeConflict::ReplaceMode)]
    );
    assert!(he_conflicts(&bindings, None).next().is_none());
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    cfg.save(&path).unwrap();
    let saved = AppConfig::load(&path).unwrap();
    assert_eq!(cfg, saved);
    assert_eq!(saved.presets["dks"], p);
}
