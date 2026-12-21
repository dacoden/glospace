// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::{
    model::{KeyboardLayout, CONFIG_VERSION},
    presets::{preset_operations, Preset, PresetKind},
};
fn tap() -> Sequence {
    Sequence {
        name: "Jump".into(),
        events: [true, false]
            .map(|press| Event {
                input: Action::decode([0, 0, 44, 0]),
                press,
                delay_ms: 25,
            })
            .to_vec(),
    }
}
fn binding(id: MacroId) -> Action {
    Action::Macro {
        id,
        mode: Mode::Held,
    }
}
#[test]
fn shared_identity_and_checked_import() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("macro.json");
    let id = MacroId::fresh();
    export(&path, id, &tap()).unwrap();
    assert!(export(&path, id, &tap()).is_err());
    let mut config = AppConfig::default();
    let (other, seq) = import(&path).unwrap();
    assert_eq!((id, tap()), (other, seq.clone()));
    let mut p = Preset::empty("Nav", KeyboardLayout::Iso);
    p.kind = PresetKind::Mapping;
    p.bindings.insert("KeyQ".into(), binding(id));
    assert!(config.insert_preset("map", p.clone()).is_err());
    config.save_macro(id, seq.clone(), None).unwrap();
    assert!(config.save_macro(id, seq.clone(), None).is_err());
    assert_eq!(Preset::from_json(&p.to_json().unwrap()).unwrap(), p);
    config.insert_preset("map", p.clone()).unwrap();
    assert!(preset_operations(&p, 0, 0).is_err());
    assert_eq!(binding(id).encode(), None);
    let board = config.ensure_device("board", KeyboardLayout::Iso);
    for (profile, layer) in [(0, 1), (2, 2)] {
        board.profiles[profile].layers[layer]
            .bindings
            .insert("F12".into(), binding(id));
    }
    assert_eq!(config.macro_references(id), 3);
    let mut revised = seq.clone();
    revised.name = "Hop".into();
    revised.events[0].delay_ms = 540;
    config.save_macro(id, revised, Some(&seq)).unwrap();
    assert_eq!(config.macro_references(id), 3);
    assert!(config.delete_macro(id).is_err());
    config.delete_preset("map").unwrap();
    assert!(config.delete_macro(id).is_err());
    let copy = MacroId::fresh();
    config.save_macro(copy, seq, None).unwrap();
    config.delete_macro(copy).unwrap();
    config.save(&dir.path().join("cfg")).unwrap();
    assert_eq!(config, AppConfig::load(&dir.path().join("cfg")).unwrap());
    config.macros.clear();
    assert!(config.validate_presets().is_err());
    let original = std::fs::read_to_string(&path).unwrap();
    for invalid in [
        original.replace("25", "65536"),
        original.replace("\"version\": 1", "\"version\": 1, \"version\": 1"),
        original.replace("25", "0"),
    ] {
        std::fs::write(&path, invalid).unwrap();
        assert!(import(&path).is_err());
    }
}

#[test]
fn v6_is_not_rewritten_on_load() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("cfg");
    let mut old = AppConfig {
        version: 6,
        ..Default::default()
    };
    let layer = old
        .ensure_device("fixture", KeyboardLayout::Iso)
        .layer_mut();
    layer.bindings.insert(
        "KeyQ".into(),
        Action::Opaque {
            bytes: [9, 1, 7, 0],
        },
    );
    let original = serde_json::to_vec(&old).unwrap();
    std::fs::write(&path, &original).unwrap();
    let baseline = AppConfig::load(&path).unwrap();
    assert_eq!(baseline.version, CONFIG_VERSION);
    assert_eq!(baseline.devices, old.devices);
    assert_eq!(std::fs::read(&path).unwrap(), original);
    let mut next = baseline.clone();
    next.save_macro(MacroId::fresh(), tap(), None).unwrap();
    next.save_if_unchanged(&path, &baseline).unwrap();
    assert!(old.save(&path).is_err());
    assert_eq!(AppConfig::load(&path).unwrap(), next);
}

#[test]
fn chords_modifiers_mouse_and_stuck_keys() {
    for (action, _, _) in inputs() {
        let mut seq = tap();
        for e in &mut seq.events {
            e.input = action;
        }
        let stream = seq.encode().unwrap();
        assert_eq!(Stream::decode(stream.bytes()).unwrap().len(), 2);
    }
    let mut seq = tap();
    let mut down = seq.events[0];
    down.input = Action::decode([0, 0, 224, 0]);
    seq.events.insert(0, down);
    assert!(seq.encode().is_err());
    seq.events.push(Event {
        press: false,
        ..down
    });
    assert_eq!(seq.duration_ms(), 100);
    assert_eq!(seq.encode().unwrap().bytes().len(), seq.bytes());
    seq.events.swap(0, 3);
    assert!(seq.encode().is_err());
    for input in [
        binding(MacroId(1)),
        Action::decode([9, 2, 7, 0]),
        Action::decode([3, 0, 0xe9, 0]),
        Action::decode([0, 224, 4, 0]),
    ] {
        let mut seq = tap();
        seq.events[0].input = input;
        assert!(seq.encode().is_err());
    }
}
#[test]
fn vacant_slots_only_all_uploads_before_references_and_failures_stop() {
    use planning::{Outcome::*, Plan, Step};
    let (a, b) = (MacroId(1), MacroId(2));
    let (x, y) = (Slot::candidate(5).unwrap(), Slot::candidate(39).unwrap());
    let mut long = tap();
    long.events = long.events.repeat(14);
    let library = Library::from([(a, long), (b, tap())]);
    let assignments = Bindings::from([("KeyA".into(), binding(a)), ("KeyB".into(), binding(b))]);
    let other = Bindings::from([("KeyA".into(), binding(a))]);
    let assignments = [(0, 0, &assignments), (2, 1, &other)];
    let pos = |p, l, k| glospace_protocol::mapping::Position::new(p, l, 0, k).unwrap();
    let (a1, b1, a2) = (pos(0, 0, 9), pos(0, 0, 40), pos(2, 1, 9));
    for vacant in [Default::default(), [x].into()] {
        assert!(Plan::new(&library, &assignments, vacant).is_err());
    }
    let plan = Plan::new(&library, &assignments, [x, y].into()).unwrap();
    assert_eq!(plan.slots.len(), 2);
    assert_eq!(plan.steps()[5], Step::Reference(a1, [9, 2, 5, 0]));
    assert_eq!(plan.steps()[7], Step::Reference(a2, [9, 2, 5, 0]));
    let record = |id| {
        let mut raw = [0; 256];
        let stream = library[&id].encode().unwrap();
        raw[..stream.bytes().len()].copy_from_slice(stream.bytes());
        raw[255] = 0xfc; // unknown padding outside the defined range
        raw
    };
    let (rx, ry) = (record(a), record(b));
    let results = [
        PageSent(x, 0),
        PageSent(x, 1),
        Record(x, &rx),
        PageSent(y, 0),
        Record(y, &ry),
        ReferenceSent(a1, [9, 2, 5, 0]),
        ReferenceSent(b1, [9, 2, 39, 0]),
        ReferenceSent(a2, [9, 2, 5, 0]),
    ];
    for end in 0..results.len() {
        assert!(!plan.assess(&results[..end]).unwrap().complete);
    }
    assert!(plan.assess(&results).unwrap().complete);
    for wrong in [[9, 0, 5, 0], [9, 2, 39, 0], [9, 2, 5, 1]] {
        let mut substituted = results;
        substituted[5] = ReferenceSent(a1, wrong);
        assert!(plan.assess(&substituted).is_err());
    }
    let mut stale = results;
    stale[5] = ReferenceSent(a2, [9, 2, 5, 0]);
    assert!(plan.assess(&stale).is_err());
    assert!(plan.assess(&[PageSent(x, 1)]).is_err());
    assert!(plan
        .assess(&[PageSent(x, 0), PageSent(x, 1), Record(y, &ry)])
        .is_err());
    assert!(plan
        .assess(&[
            PageSent(x, 0),
            PageSent(x, 1),
            ReferenceSent(a1, [9, 2, 5, 0])
        ])
        .is_err());
    let wrong = plan
        .assess(&[PageSent(x, 0), PageSent(x, 1), Record(x, &ry)])
        .unwrap();
    assert!(wrong.failed && wrong.verified.is_empty() && wrong.sent_references == 0);
    let partial = plan.assess(&[PageSent(x, 0), Failed]).unwrap();
    assert!(partial.failed && !partial.complete && partial.touched.contains(&x));
    assert_eq!(partial.sent_references, 0);
    let partial = plan
        .assess(&[
            PageSent(x, 0),
            PageSent(x, 1),
            Record(x, &rx),
            PageSent(y, 0),
            Record(y, &ry),
            ReferenceSent(a1, [9, 2, 5, 0]),
            Failed,
        ])
        .unwrap();
    assert_eq!(partial.sent_references, 1);
    assert!(partial.failed && !partial.complete);
}
