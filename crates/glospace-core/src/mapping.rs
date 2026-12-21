// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
//! Sparse local intentions. Absence means leave untouched. Raw observations
//! are never defaults, authorization, send receipts or proof of persistence.
use crate::{keymap::keybed, model::KeyboardLayout};
use glospace_protocol::mapping::{Page, Position};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub mod advanced;
use advanced::ToggleStyle;

pub type Bindings = BTreeMap<String, Action>;
pub const BLOCKED: &str = "Local editing only · Keyboard mapping is not yet verified.";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Modifier {
    Ctrl,
    Shift,
    Alt,
    Meta,
}

impl Modifier {
    pub const ALL: [Self; 4] = [Self::Ctrl, Self::Shift, Self::Alt, Self::Meta];
    pub fn label(self) -> &'static str {
        match self {
            Self::Ctrl => "Ctrl",
            Self::Shift => "Shift",
            Self::Alt => "Alt",
            Self::Meta => "Super",
        }
    }
    fn code(self) -> u8 {
        match self {
            Self::Ctrl => 224,
            Self::Shift => 225,
            Self::Alt => 226,
            Self::Meta => 227,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Action {
    Chord {
        first: Modifier,
        second: Modifier,
        usage: u8,
    },
    Dks {
        threshold_hundredths: u16,
        stages: [Option<advanced::Stroke>; 4],
    },
    ModTap {
        tap: u8,
        hold: u8,
        timeout_ms: u16,
    },
    Toggle {
        usage: u8,
        style: ToggleStyle,
    },
    Macro {
        id: crate::macros::MacroId,
        mode: crate::macros::Mode,
    },
    Keyboard {
        usage: u8,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        modifier: Option<Modifier>,
    },
    Consumer {
        usage: u16,
    },
    Mouse {
        button: u8,
    },
    /// Kept byte-for-byte, never turned into a command.
    Opaque {
        bytes: [u8; 4],
    },
}

// Keyboard page 07, usages 04..61 plus the ISO switch and modifiers.
// Names are logical outputs, independent of the physical legends.
const KEYS: &[&str] = &[
    "A",
    "B",
    "C",
    "D",
    "E",
    "F",
    "G",
    "H",
    "I",
    "J",
    "K",
    "L",
    "M",
    "N",
    "O",
    "P",
    "Q",
    "R",
    "S",
    "T",
    "U",
    "V",
    "W",
    "X",
    "Y",
    "Z",
    "1",
    "2",
    "3",
    "4",
    "5",
    "6",
    "7",
    "8",
    "9",
    "0",
    "Enter",
    "Escape",
    "Backspace",
    "Tab",
    "Space",
    "Minus",
    "Equal",
    "Left bracket",
    "Right bracket",
    "Backslash",
    "ISO #",
    "Semicolon",
    "Quote",
    "Backquote",
    "Comma",
    "Period",
    "Slash",
    "Caps Lock",
    "F1",
    "F2",
    "F3",
    "F4",
    "F5",
    "F6",
    "F7",
    "F8",
    "F9",
    "F10",
    "F11",
    "F12",
    "Print Screen",
    "Scroll Lock",
    "Pause",
    "Insert",
    "Home",
    "Page Up",
    "Delete",
    "End",
    "Page Down",
    "Right arrow",
    "Left arrow",
    "Down arrow",
    "Up arrow",
    "Num Lock",
    "Keypad /",
    "Keypad *",
    "Keypad −",
    "Keypad +",
    "Keypad Enter",
    "Keypad 1",
    "Keypad 2",
    "Keypad 3",
    "Keypad 4",
    "Keypad 5",
    "Keypad 6",
    "Keypad 7",
    "Keypad 8",
    "Keypad 9",
];
// Button bit order. CORE reverses the forward/back aliases in its macro
// table, so keep the two auxiliary buttons numbered in the editor.
const MOUSE: [&str; 5] = [
    "Left click",
    "Right click",
    "Middle click",
    "Mouse button 4",
    "Mouse button 5",
];
const MEDIA: &[(u16, &str)] = &[
    (0xcd, "Play / pause"),
    (0xb7, "Stop"),
    (0xb5, "Next track"),
    (0xb6, "Previous track"),
    (0xe2, "Mute"),
    (0xe9, "Volume up"),
    (0xea, "Volume down"),
];

fn name(usage: u8) -> Option<&'static str> {
    match usage {
        100 => Some("ISO backslash"),
        224..=230 => Some(
            [
                "Left Ctrl",
                "Left Shift",
                "Left Alt",
                "Left Super",
                "Right Ctrl",
                "Right Shift",
                "Right Alt",
            ][(usage - 224) as usize],
        ),
        _ => KEYS.get(usize::from(usage.checked_sub(4)?)).copied(),
    }
}

impl Action {
    pub fn choices() -> impl Iterator<Item = (Self, &'static str, &'static str)> {
        (4..=57)
            .chain([100])
            .chain(58..=97)
            .chain(224..=230)
            .filter_map(|usage| {
                let group = match usage {
                    4..=39 => "Letters & numbers",
                    58..=69 => "Function",
                    70..=82 => "Navigation",
                    83..=97 => "Keypad",
                    224.. => "Modifiers",
                    _ => "Typing",
                };
                Some((
                    Self::Keyboard {
                        usage,
                        modifier: None,
                    },
                    group,
                    name(usage)?,
                ))
            })
            .chain(
                MEDIA
                    .iter()
                    .map(|&(usage, label)| (Self::Consumer { usage }, "Media", label)),
            )
            .chain(MOUSE.iter().enumerate().map(|(i, &label)| {
                (
                    Self::Mouse {
                        button: i as u8 + 1,
                    },
                    "Mouse",
                    label,
                )
            }))
    }

    pub fn label(self) -> String {
        match self {
            Self::Chord {
                first,
                second,
                usage,
            } => format!(
                "{} + {} + {}",
                first.label(),
                second.label(),
                name(usage).unwrap_or("?")
            ),
            Self::Dks { stages, .. } => format!(
                "DKS · {}",
                stages
                    .map(|stage| match stage {
                        None => "–",
                        Some(s) => name(s.usage).unwrap_or("?"),
                    })
                    .join(" / ")
            ),
            Self::ModTap {
                tap,
                hold,
                timeout_ms,
            } => format!(
                "Tap {} · Hold {} · {timeout_ms} ms",
                name(tap).unwrap_or("?"),
                name(hold).unwrap_or("?")
            ),
            Self::Toggle { usage, style } => {
                format!("Toggle {} · {}", name(usage).unwrap_or("?"), style.label())
            }
            Self::Macro { id, mode } => format!("Macro {id} · {}", mode.label()),
            Self::Keyboard { usage, modifier } => {
                let key = name(usage).unwrap_or("Unknown");
                modifier.map_or_else(|| key.to_owned(), |m| format!("{} + {key}", m.label()))
            }
            Self::Consumer { usage } => MEDIA
                .iter()
                .find(|x| x.0 == usage)
                .map_or("Unknown", |x| x.1)
                .into(),
            Self::Mouse { button } => match button {
                1..=5 => MOUSE[usize::from(button - 1)],
                _ => "Unknown",
            }
            .into(),
            Self::Opaque { .. } => "Unrecognized".into(),
        }
    }

    pub fn encode(self) -> Option<[u8; 4]> {
        match self {
            Self::Chord {
                first,
                second,
                usage,
            } if first != second && usage < 224 && name(usage).is_some() => {
                Some([0, first.code(), second.code(), usage])
            }
            Self::Keyboard { usage, modifier }
                if name(usage).is_some() && (usage < 224 || modifier.is_none()) =>
            {
                Some([0, modifier.map_or(0, Modifier::code), usage, 0])
            }
            Self::Consumer { usage } if MEDIA.iter().any(|x| x.0 == usage) => {
                let [lo, hi] = usage.to_le_bytes();
                Some([3, 0, lo, hi])
            }
            Self::Mouse {
                button: button @ 1..=5,
            } => Some([1, 0, 0xef + button, if button == 1 { 2 } else { 0 }]),
            _ => None,
        }
    }

    pub fn decode(bytes: [u8; 4]) -> Self {
        let action = match bytes {
            [0, m @ 224..=227, n @ 224..=227, usage] if usage != 0 => Self::Chord {
                first: Modifier::ALL[usize::from(m - 224)],
                second: Modifier::ALL[usize::from(n - 224)],
                usage,
            },
            [0, m, usage, 0] => Self::Keyboard {
                usage,
                modifier: Modifier::ALL.into_iter().find(|v| v.code() == m),
            },
            [1, 0, code @ 0xf0..=0xf4, _] => Self::Mouse {
                button: code - 0xef,
            },
            [3, 0, lo, hi] => Self::Consumer {
                usage: u16::from_le_bytes([lo, hi]),
            },
            _ => return Self::Opaque { bytes },
        };
        if action.encode() == Some(bytes) {
            action
        } else {
            Self::Opaque { bytes }
        }
    }
}

/// A normal edit must keep unfamiliar local records byte-for-byte. Explicit
/// deletion of an entire preset is a separate library action.
pub(crate) fn check_preserved(before: &Bindings, after: &Bindings) -> Result<(), String> {
    for (key, action) in before {
        if matches!(action, Action::Opaque { .. }) && after.get(key) != Some(action) {
            return Err(format!(
                "Cannot overwrite the unrecognized binding on {key}."
            ));
        }
    }
    Ok(())
}

/// Copy a sparse library patch. Opaque source values are observations only,
/// never instructions to rebind a different context.
pub fn merge(base: &Bindings, patch: &Bindings) -> Result<Bindings, String> {
    let mut result = base.clone();
    for (key, &action) in patch {
        if !matches!(action, Action::Opaque { .. }) {
            result.insert(key.clone(), action);
        }
    }
    check_preserved(base, &result)?;
    Ok(result)
}

pub fn source(layout: KeyboardLayout, key: &str) -> Option<u8> {
    keybed(layout).find_map(|(name, slot)| (key == name && name != "Fn").then_some(slot))
}

#[derive(Debug)]
pub struct Change {
    pub key: String,
    pub action: Action,
    pub position: Position,
    advanced: Option<glospace_protocol::mapping::advanced::Bundle>,
}

#[derive(Debug)]
pub struct MappingPlan {
    layout: KeyboardLayout,
    pub changes: Vec<Change>,
    pub preserved: Vec<String>,
}

impl MappingPlan {
    pub fn new(
        layout: KeyboardLayout,
        bindings: &Bindings,
        profile: u8,
        layer: u8,
    ) -> Result<Self, String> {
        glospace_protocol::profile_layer_to_fw_value(profile, layer).map_err(|e| e.to_string())?;
        let mut changes = Vec::new();
        let mut preserved = Vec::new();
        for (key, &action) in bindings {
            let slot = source(layout, key)
                .ok_or_else(|| format!("Reserved or unavailable mapping key: {key}"))?;
            if matches!(action, Action::Opaque { .. }) {
                preserved.push(key.clone());
                continue;
            }
            let advanced = action.plan_for(layout, key)?;
            let position =
                Position::new(profile, layer, 0, slot).ok_or("Invalid mapping address")?;
            changes.push(Change {
                key: key.clone(),
                action,
                position,
                advanced,
            });
        }
        changes.sort_by_key(|c| c.position.slot());
        Ok(Self {
            layout,
            changes,
            preserved,
        })
    }

    pub fn descriptions(&self) -> Vec<String> {
        let mut lines = vec![
            BLOCKED.into(),
            format!(
                "{} proposed bindings. Unlisted keys unchanged.",
                self.changes.len()
            ),
        ];
        for change in &self.changes {
            let position = change.position;
            if let Some(bundle) = change.advanced {
                lines.push(advanced::description(change, bundle));
            } else if matches!(change.action, Action::Macro { .. }) {
                lines.push(format!(
                    "{} → {} · requires verified macro storage first, no slot allocated",
                    change.key,
                    change.action.label()
                ));
            } else if self.layout != KeyboardLayout::Iso {
                lines.push(format!(
                    "{} → {} · layout preview only",
                    change.key,
                    change.action.label()
                ));
            } else if let Some(record) = change.action.encode() {
                let payload = position.patch_preview(record);
                lines.push(format!(
                    "{} → {} · slot {} · 0x13 payload {:02X?}",
                    change.key,
                    change.action.label(),
                    position.slot(),
                    &payload[..12]
                ));
            }
        }
        if self.changes.iter().any(|change| change.advanced.is_some()) {
            lines.push("Active pair required. Bank changes and mode activation are separate and can overwrite travel, Rapid Trigger and deadzone. No verified cancellation, timing or restoration.".into());
        }
        for key in &self.preserved {
            lines.push(format!("{key} · unknown record preserved, no proposal"));
        }
        lines
    }

    /// Compare complete, already associated offline pages. No partial result on
    /// missing banks or an unfamiliar source. Never guess a default assignment.
    pub fn compare(&self, pages: &BTreeMap<Page, [u8; 64]>) -> Result<Vec<&Change>, String> {
        if self.layout != KeyboardLayout::Iso {
            return Err("Archived mapping pages require the exact wired ISO layout".into());
        }
        let mut changed = Vec::new();
        for change in &self.changes {
            if change.advanced.is_some() {
                return Err(
                    "Advanced actions require all four banks and separate HE evidence".into(),
                );
            }
            if matches!(change.action, Action::Macro { .. }) {
                return Err("Macro slot and content are unverified".into());
            }
            for bank in 0..4 {
                let position = change.position.in_bank(bank).ok_or("Invalid bank")?;
                let record = pages
                    .get(&position.page)
                    .and_then(|bytes| position.record(bytes))
                    .ok_or("Missing mapping page")?;
                if bank != 0 {
                    if record != [0; 4] {
                        return Err(format!("{} uses additional actions", change.key));
                    }
                } else if matches!(Action::decode(record), Action::Opaque { .. }) {
                    return Err(format!("{} has an unknown original binding", change.key));
                } else if change.action.encode() != Some(record) {
                    changed.push(change);
                }
            }
        }
        Ok(changed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        model::{AppConfig, KeyboardLayout::*, CONFIG_VERSION},
        presets::{preset_operations, preset_plan, Preset, PresetKind},
    };

    fn patch() -> Preset {
        let mut preset = Preset::empty("Writing", Iso);
        preset.kind = PresetKind::Mapping;
        preset.bindings.insert(
            "F12".into(),
            Action::Keyboard {
                usage: 6,
                modifier: Some(Modifier::Ctrl),
            },
        );
        preset
    }

    #[test]
    fn exact_sources_are_separate_from_logical_usage_and_lighting_slots() {
        let mut unique = std::collections::BTreeSet::new();
        for (key, slot) in keybed(Iso) {
            assert!(unique.insert(slot));
            assert_eq!(source(Iso, key), (key != "Fn").then_some(slot));
        }
        assert_eq!(unique.len(), 81);
        for (key, slot) in [
            ("Enter", 80),
            ("BackslashLeft", 10),
            ("Hashtag", 81),
            ("KeyA", 9),
            ("F12", 78),
            ("End", 88),
        ] {
            assert_eq!(source(Iso, key), Some(slot));
        }
        for key in [
            "Fn",
            "EncoderUp",
            "EncoderClick",
            "Badge",
            "Backslash",
            "NotAKey",
        ] {
            assert_eq!(source(Iso, key), None);
        }
        assert_eq!(source(Ansi, "Enter"), Some(81));
        assert_eq!(source(Ansi, "Hashtag"), None);
        assert_eq!(Action::decode([0, 0, 4, 0]).label(), "A");
        assert_eq!(Action::decode([0, 0, 69, 0]).label(), "F12");
        assert_eq!(Action::decode([0, 224, 6, 0]).label(), "Ctrl + C");
        assert_eq!(Action::decode([3, 0, 0xe9, 0]).label(), "Volume up");
        assert_eq!(Action::decode([0, 0, 0x64, 0]).label(), "ISO backslash");
        assert_eq!(Action::decode([1, 0, 240, 2]).label(), "Left click");
        assert_eq!(Action::decode([1, 0, 244, 0]).label(), "Mouse button 5");
        for (action, _, label) in Action::choices() {
            assert_eq!(action.label(), label);
            assert_eq!(Action::decode(action.encode().unwrap()), action);
        }
        for bytes in [
            [0; 4],
            [0, 9, 4, 0],
            [1, 0, 240, 0],
            [1, 0, 248, 255],
            [0, 224, 0, 0],
            [0, 224, 224, 10],
            [0, 224, 225, 224],
            [0, 224, 228, 10],
            [9, 1, 1, 0],
            [10, 1, 0, 0],
            [8, 0, 3, 0],
            [255; 4],
        ] {
            assert_eq!(Action::decode(bytes), Action::Opaque { bytes });
            assert_eq!(Action::decode(bytes).encode(), None);
        }
    }

    #[test]
    fn only_a_complete_unambiguous_offline_capture_can_be_compared() {
        let mut draft = patch();
        draft
            .bindings
            .insert("KeyA".into(), Action::decode([0, 0, 4, 0]));
        draft
            .bindings
            .insert("KeyB".into(), Action::decode([9, 0, 3, 0]));
        let plan = MappingPlan::new(Iso, &draft.bindings, 2, 1).unwrap();
        assert_eq!(plan.preserved, ["KeyB"]);
        let mut pages = BTreeMap::new();
        for change in &plan.changes {
            for bank in 0..4 {
                let pos = change.position.in_bank(bank).unwrap();
                let bytes = pages.entry(pos.page).or_insert([0; 64]);
                let off = pos.byte_offset();
                if bank == 0 {
                    bytes[off..off + 4].copy_from_slice(&[0, 0, 4, 0]);
                }
            }
        }
        let pos = plan.changes[1].position;
        let off = pos.byte_offset();
        pages.get_mut(&pos.page).unwrap()[off + 4..off + 8].copy_from_slice(&[7; 4]);
        let before = pages.clone();
        let delta = plan.compare(&pages).unwrap();
        assert_eq!(delta.len(), 1);
        assert_eq!(delta[0].key, "F12");
        assert_eq!(
            &pos.patch_preview(delta[0].action.encode().unwrap())[..5],
            &[0x13, 2, 78, 1, 0]
        );
        assert_eq!(pages, before);
        let aux = pos.in_bank(3).unwrap();
        pages.remove(&aux.page);
        assert!(plan.compare(&pages).is_err());
        pages.insert(aux.page, [1; 64]);
        assert!(plan.compare(&pages).is_err());
        pages.insert(aux.page, [0; 64]);
        pages.get_mut(&pos.page).unwrap()[off] = 9;
        assert!(plan.compare(&pages).is_err());
        assert!(MappingPlan::new(Iso, &draft.bindings, 1, 2)
            .unwrap()
            .compare(&before)
            .is_err());
    }

    #[test]
    fn v5_and_library_round_trip_without_assuming_a_successful_send() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("profiles.json");
        let mut old = AppConfig {
            version: 5,
            ..Default::default()
        };
        let board = old.ensure_device("board", Iso);
        board.profile_mut().polling_rate_hz = 4000;
        board.layer_mut().input_latency_ms = 8;
        let before = crate::full_profile_operations(board).unwrap();
        let bytes = serde_json::to_vec(&old).unwrap();
        std::fs::write(&path, &bytes).unwrap();
        let baseline = AppConfig::load(&path).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
        let mut config = baseline.clone();
        let mut preset = patch();
        preset.bindings.insert(
            "KeyA".into(),
            Action::Opaque {
                bytes: [9, 0, 7, 0],
            },
        );
        assert_eq!(
            Preset::from_json(&preset.to_json().unwrap()).unwrap(),
            preset
        );
        config.insert_preset("map", preset.clone()).unwrap();
        config.assign_preset("board", 0, "map", 1).unwrap();
        let board = config.device_mut("board").unwrap();
        assert!(preset.record_applied(board, 0, 0).is_err());
        preset.save_to_profile(board).unwrap();
        let mut draft = Preset::workspace_draft(PresetKind::Mapping, board.profile(), 0).unwrap();
        draft.bindings.remove("F12");
        let mut invalid = draft.clone();
        invalid.bindings.clear();
        assert!(invalid.save_to_profile(board).is_err());
        assert_eq!(board.layer().bindings, preset.bindings);
        draft.save_to_profile(board).unwrap();
        assert_eq!(board.layer().bindings["KeyA"], preset.bindings["KeyA"]);
        assert!(board.profile().layers[1].bindings.is_empty());
        assert!(board.profiles[1].layers[0].bindings.is_empty());
        assert_eq!(board.layer().input_latency_ms, 8);
        assert_eq!(board.profile().polling_rate_hz, 4000);
        // The global HE write cannot safely coexist with an opaque assignment.
        assert!(crate::full_profile_operations(board)
            .unwrap_err()
            .contains("KeyA"));
        let mut ordinary = board.clone();
        ordinary.layer_mut().bindings.remove("KeyA");
        assert_eq!(crate::full_profile_operations(&ordinary).unwrap(), before);
        config.save_if_unchanged(&path, &baseline).unwrap();
        assert!(old.save(&path).is_err());
        let saved = AppConfig::load(&path).unwrap();
        assert_eq!(saved.version, CONFIG_VERSION);
        assert_eq!(saved, config);
        assert_eq!(saved.presets["map"], preset);
    }

    #[test]
    fn no_mapping_becomes_an_executable_operation() {
        let mut preset = patch();
        for p in 0..3 {
            for l in 0..3 {
                let plan = preset_plan(&preset, p, l).unwrap();
                assert!(plan
                    .descriptions()
                    .iter()
                    .any(|s| s.contains("F12 → Ctrl + C")));
                assert_eq!(plan.into_operations().unwrap_err(), BLOCKED);
            }
        }
        let device = crate::DeviceDescriptor {
            id: "fixture".into(),
            path: "unused".into(),
            name: "Fixture".into(),
            device_type: "keyboard".into(),
            layout: "ISO".into(),
            vendor_id: 0x342d,
            product_id: 0xe3de,
        };
        assert!(crate::presets::validate_device(&preset, &device).is_err());
        let ansi = MappingPlan::new(Ansi, &preset.bindings, 0, 0).unwrap();
        assert!(!ansi.descriptions().join(" ").contains("0x13"));
        assert!(ansi.compare(&BTreeMap::new()).is_err());
        assert!(preset_plan(&preset, 3, 1).is_err());
        assert!(preset_plan(&preset, 0, 3).is_err());
        preset.polling_rate_hz = Some(4000);
        assert!(preset.validate().is_err());
        preset.polling_rate_hz = None;
        preset.kind = PresetKind::Lighting;
        assert!(preset_operations(&preset, 0, 0).is_err());
        preset.kind = PresetKind::Mapping;
        preset
            .bindings
            .insert("Fn".into(), Action::decode([0, 0, 4, 0]));
        assert!(preset.validate().is_err());
    }
}
