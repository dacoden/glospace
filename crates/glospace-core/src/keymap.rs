// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
use crate::model::KeyboardLayout;

const COMMON: &[(&str, u8)] = &[
    ("Escape", 0),
    ("F1", 12),
    ("F2", 18),
    ("F3", 24),
    ("F4", 30),
    ("F5", 36),
    ("F6", 42),
    ("F7", 48),
    ("F8", 54),
    ("F9", 60),
    ("F10", 66),
    ("F11", 72),
    ("F12", 78),
    ("Backquote", 1),
    ("Digit1", 7),
    ("Digit2", 13),
    ("Digit3", 19),
    ("Digit4", 25),
    ("Digit5", 31),
    ("Digit6", 37),
    ("Digit7", 43),
    ("Digit8", 49),
    ("Digit9", 55),
    ("Digit0", 61),
    ("Minus", 67),
    ("Equal", 73),
    ("Backspace", 79),
    ("Delete", 85),
    ("Tab", 2),
    ("KeyQ", 8),
    ("KeyW", 14),
    ("KeyE", 20),
    ("KeyR", 26),
    ("KeyT", 32),
    ("KeyY", 38),
    ("KeyU", 44),
    ("KeyI", 50),
    ("KeyO", 56),
    ("KeyP", 62),
    ("BracketLeft", 68),
    ("BracketRight", 74),
    ("PageUp", 86),
    ("CapsLock", 3),
    ("KeyA", 9),
    ("KeyS", 15),
    ("KeyD", 21),
    ("KeyF", 27),
    ("KeyG", 33),
    ("KeyH", 39),
    ("KeyJ", 45),
    ("KeyK", 51),
    ("KeyL", 57),
    ("Semicolon", 63),
    ("Quote", 69),
    ("PageDown", 87),
    ("ShiftLeft", 4),
    ("KeyZ", 16),
    ("KeyX", 22),
    ("KeyC", 28),
    ("KeyV", 34),
    ("KeyB", 40),
    ("KeyN", 46),
    ("KeyM", 52),
    ("Comma", 58),
    ("Period", 64),
    ("Slash", 70),
    ("ShiftRight", 76),
    ("ArrowUp", 82),
    ("End", 88),
    ("ControlLeft", 5),
    ("MetaLeft", 17),
    ("AltLeft", 23),
    ("Space", 35),
    ("AltRight", 47),
    ("Fn", 53),
    ("ArrowLeft", 77),
    ("ArrowDown", 83),
    ("ArrowRight", 89),
];
const ISO: &[(&str, u8)] = &[("Enter", 80), ("Hashtag", 81), ("BackslashLeft", 10)];
const ANSI: &[(&str, u8)] = &[("Backslash", 80), ("Enter", 81)];

/// Lighting only. The wired ISO badge occupies the otherwise unused cell (0, 14).
/// Keep the original host numbering in physical_key_id for legacy profile replay.
pub(crate) const ISO_BADGE_LED: u8 = 84;

/// Typing and function keys only. Excludes the badge.
pub(crate) fn keybed(layout: KeyboardLayout) -> impl Iterator<Item = (&'static str, u8)> {
    let extra = match layout {
        KeyboardLayout::Iso => ISO,
        KeyboardLayout::Ansi => ANSI,
    };
    COMMON.iter().chain(extra).copied()
}

/// Translate the logical key names stored in GloSpace profiles to the
/// physical lighting/actuation slots used by the keyboard firmware.
pub fn physical_key_id(layout: KeyboardLayout, logical_id: &str) -> Option<u8> {
    if logical_id == "Badge" {
        return Some(158);
    }
    keybed(layout).find_map(|(name, id)| (logical_id == name).then_some(id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_overrides_match_core_mapping() {
        assert_eq!(physical_key_id(KeyboardLayout::Ansi, "Enter"), Some(81));
        assert_eq!(physical_key_id(KeyboardLayout::Ansi, "Backslash"), Some(80));
        assert_eq!(physical_key_id(KeyboardLayout::Iso, "Enter"), Some(80));
        assert_eq!(physical_key_id(KeyboardLayout::Iso, "Hashtag"), Some(81));
        assert_eq!(
            physical_key_id(KeyboardLayout::Iso, "BackslashLeft"),
            Some(10)
        );
        assert_eq!(physical_key_id(KeyboardLayout::Ansi, "Hashtag"), None);
    }
}
