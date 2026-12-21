// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum KeyboardLayout {
    Ansi,
    #[default]
    Iso,
}

impl KeyboardLayout {
    pub const ALL: [Self; 2] = [Self::Iso, Self::Ansi];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Ansi => "ANSI",
            Self::Iso => "ISO",
        }
    }

    pub fn from_label(label: &str) -> Self {
        if label.eq_ignore_ascii_case("ANSI") {
            Self::Ansi
        } else {
            Self::Iso
        }
    }
}
