// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
pub(crate) mod surface;
use crate::model::KeyboardLayout;

#[derive(Debug, Clone, Copy)]
pub struct KeyDef {
    pub logical_id: &'static str,
    pub physical_id: u8,
    pub label: &'static str,
    pub width: f32,
}

const fn key(logical_id: &'static str, physical_id: u8, label: &'static str) -> KeyDef {
    KeyDef {
        logical_id,
        physical_id,
        label,
        width: 1.0,
    }
}

const fn wide(
    logical_id: &'static str,
    physical_id: u8,
    label: &'static str,
    width: f32,
) -> KeyDef {
    KeyDef {
        logical_id,
        physical_id,
        label,
        width,
    }
}

const ROW_0: &[KeyDef] = &[
    key("Escape", 0, "Esc"),
    key("F1", 12, "F1"),
    key("F2", 18, "F2"),
    key("F3", 24, "F3"),
    key("F4", 30, "F4"),
    key("F5", 36, "F5"),
    key("F6", 42, "F6"),
    key("F7", 48, "F7"),
    key("F8", 54, "F8"),
    key("F9", 60, "F9"),
    key("F10", 66, "F10"),
    key("F11", 72, "F11"),
    key("F12", 78, "F12"),
    key("Badge", 158, "Badge"),
];

const ROW_1: &[KeyDef] = &[
    key("Backquote", 1, "`"),
    key("Digit1", 7, "1"),
    key("Digit2", 13, "2"),
    key("Digit3", 19, "3"),
    key("Digit4", 25, "4"),
    key("Digit5", 31, "5"),
    key("Digit6", 37, "6"),
    key("Digit7", 43, "7"),
    key("Digit8", 49, "8"),
    key("Digit9", 55, "9"),
    key("Digit0", 61, "0"),
    key("Minus", 67, "-"),
    key("Equal", 73, "="),
    wide("Backspace", 79, "Backspace", 2.0),
    key("Delete", 85, "Del"),
];

const ISO_ROW_2: &[KeyDef] = &[
    wide("Tab", 2, "Tab", 1.5),
    key("KeyQ", 8, "Q"),
    key("KeyW", 14, "W"),
    key("KeyE", 20, "E"),
    key("KeyR", 26, "R"),
    key("KeyT", 32, "T"),
    key("KeyY", 38, "Y"),
    key("KeyU", 44, "U"),
    key("KeyI", 50, "I"),
    key("KeyO", 56, "O"),
    key("KeyP", 62, "P"),
    key("BracketLeft", 68, "["),
    key("BracketRight", 74, "]"),
    wide("Enter", 80, "Enter", 1.35),
    key("PageUp", 86, "PgUp"),
];

const ISO_ROW_3: &[KeyDef] = &[
    wide("CapsLock", 3, "Caps", 1.75),
    key("KeyA", 9, "A"),
    key("KeyS", 15, "S"),
    key("KeyD", 21, "D"),
    key("KeyF", 27, "F"),
    key("KeyG", 33, "G"),
    key("KeyH", 39, "H"),
    key("KeyJ", 45, "J"),
    key("KeyK", 51, "K"),
    key("KeyL", 57, "L"),
    key("Semicolon", 63, ";"),
    key("Quote", 69, "'"),
    key("Hashtag", 81, "#"),
    key("PageDown", 87, "PgDn"),
];

const ISO_ROW_4: &[KeyDef] = &[
    wide("ShiftLeft", 4, "Shift", 1.45),
    key("BackslashLeft", 10, "\\"),
    key("KeyZ", 16, "Z"),
    key("KeyX", 22, "X"),
    key("KeyC", 28, "C"),
    key("KeyV", 34, "V"),
    key("KeyB", 40, "B"),
    key("KeyN", 46, "N"),
    key("KeyM", 52, "M"),
    key("Comma", 58, ","),
    key("Period", 64, "."),
    key("Slash", 70, "/"),
    wide("ShiftRight", 76, "Shift", 1.6),
    key("ArrowUp", 82, "↑"),
    key("End", 88, "End"),
];

const ANSI_ROW_2: &[KeyDef] = &[
    wide("Tab", 2, "Tab", 1.5),
    key("KeyQ", 8, "Q"),
    key("KeyW", 14, "W"),
    key("KeyE", 20, "E"),
    key("KeyR", 26, "R"),
    key("KeyT", 32, "T"),
    key("KeyY", 38, "Y"),
    key("KeyU", 44, "U"),
    key("KeyI", 50, "I"),
    key("KeyO", 56, "O"),
    key("KeyP", 62, "P"),
    key("BracketLeft", 68, "["),
    key("BracketRight", 74, "]"),
    wide("Backslash", 80, "\\", 1.5),
    key("PageUp", 86, "PgUp"),
];

const ANSI_ROW_3: &[KeyDef] = &[
    wide("CapsLock", 3, "Caps", 1.75),
    key("KeyA", 9, "A"),
    key("KeyS", 15, "S"),
    key("KeyD", 21, "D"),
    key("KeyF", 27, "F"),
    key("KeyG", 33, "G"),
    key("KeyH", 39, "H"),
    key("KeyJ", 45, "J"),
    key("KeyK", 51, "K"),
    key("KeyL", 57, "L"),
    key("Semicolon", 63, ";"),
    key("Quote", 69, "'"),
    wide("Enter", 81, "Enter", 2.25),
    key("PageDown", 87, "PgDn"),
];

const ANSI_ROW_4: &[KeyDef] = &[
    wide("ShiftLeft", 4, "Shift", 2.25),
    key("KeyZ", 16, "Z"),
    key("KeyX", 22, "X"),
    key("KeyC", 28, "C"),
    key("KeyV", 34, "V"),
    key("KeyB", 40, "B"),
    key("KeyN", 46, "N"),
    key("KeyM", 52, "M"),
    key("Comma", 58, ","),
    key("Period", 64, "."),
    key("Slash", 70, "/"),
    wide("ShiftRight", 76, "Shift", 2.25),
    key("ArrowUp", 82, "↑"),
    key("End", 88, "End"),
];

const ROW_5: &[KeyDef] = &[
    wide("ControlLeft", 5, "Ctrl", 1.25),
    wide("MetaLeft", 17, "Meta", 1.25),
    wide("AltLeft", 23, "Alt", 1.25),
    wide("Space", 35, "Space", 6.25),
    wide("AltRight", 47, "AltGr", 1.25),
    wide("Fn", 53, "Fn", 1.25),
    key("ArrowLeft", 77, "←"),
    key("ArrowDown", 83, "↓"),
    key("ArrowRight", 89, "→"),
];

const ISO_ROWS: &[&[KeyDef]] = &[ROW_0, ROW_1, ISO_ROW_2, ISO_ROW_3, ISO_ROW_4, ROW_5];
const ANSI_ROWS: &[&[KeyDef]] = &[ROW_0, ROW_1, ANSI_ROW_2, ANSI_ROW_3, ANSI_ROW_4, ROW_5];

pub fn rows(layout: KeyboardLayout) -> &'static [&'static [KeyDef]] {
    match layout {
        KeyboardLayout::Ansi => ANSI_ROWS,
        KeyboardLayout::Iso => ISO_ROWS,
    }
}

#[cfg(test)]
pub fn physical_key_id(layout: KeyboardLayout, logical_id: &str) -> Option<u8> {
    glospace_core::keymap::physical_key_id(layout, logical_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_rendered_key_matches_the_backend_mapping() {
        for layout in [KeyboardLayout::Ansi, KeyboardLayout::Iso] {
            for key in rows(layout).iter().flat_map(|row| row.iter()) {
                assert_eq!(
                    physical_key_id(layout, key.logical_id),
                    Some(key.physical_id),
                    "{}",
                    key.logical_id
                );
            }
        }
    }

    #[test]
    fn ansi_and_iso_overrides_match_core_mapping() {
        assert_eq!(physical_key_id(KeyboardLayout::Ansi, "Enter"), Some(81));
        assert_eq!(physical_key_id(KeyboardLayout::Ansi, "Backslash"), Some(80));
        assert_eq!(physical_key_id(KeyboardLayout::Iso, "Enter"), Some(80));
        assert_eq!(physical_key_id(KeyboardLayout::Iso, "Hashtag"), Some(81));
        assert_eq!(
            physical_key_id(KeyboardLayout::Iso, "BackslashLeft"),
            Some(10)
        );
    }

    #[test]
    fn common_keys_keep_the_same_physical_ids() {
        for logical_id in ["Escape", "KeyA", "Period", "ArrowRight", "Badge"] {
            assert_eq!(
                physical_key_id(KeyboardLayout::Ansi, logical_id),
                physical_key_id(KeyboardLayout::Iso, logical_id)
            );
        }
    }
}
