// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum LightingTarget {
    Keybed,
    Side,
    #[default]
    Both,
}
impl LightingTarget {
    pub fn label(self) -> &'static str {
        match self {
            Self::Keybed => "Keybed",
            Self::Side => "Side LEDs",
            Self::Both => "Both",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum LightingMode {
    #[default]
    All,
    PerKey,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum KeyTargetMode {
    #[default]
    All,
    PerKey,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LightingChoice {
    pub color: [u8; 3],
    pub brightness: u8,
}

impl Default for LightingChoice {
    fn default() -> Self {
        Self {
            color: [255, 255, 0],
            brightness: 100,
        }
    }
}

impl LightingChoice {
    pub(super) fn normalize(&mut self) {
        self.brightness = self.brightness.min(100);
    }

    pub fn hex(self) -> String {
        format!(
            "#{:02X}{:02X}{:02X}",
            self.color[0], self.color[1], self.color[2]
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct LightingSettings {
    pub target: LightingTarget,
    /// None preserves legacy linked colors; Some stores an independent side color.
    pub side_palette: Option<LightingChoice>,
    pub mode: LightingMode,
    pub palette: LightingChoice,
    pub per_key: BTreeMap<String, LightingChoice>,
}

impl LightingSettings {
    pub(super) fn normalize(&mut self) {
        self.palette.normalize();
        if let Some(side) = &mut self.side_palette {
            side.normalize();
        }
        for choice in self.per_key.values_mut() {
            choice.normalize();
        }
    }
}
