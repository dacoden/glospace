// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
use crate::model::KeyboardLayout;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// None means unchanged, never an implicit hardware default.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Preset {
    pub kind: PresetKind,
    pub name: String,
    pub description: String,
    pub layout: KeyboardLayout,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub performance: Option<PerformanceScope>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input_latency_ms: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub polling_rate_hz: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lighting: Option<PresetLighting>,
    #[serde(
        default,
        skip_serializing_if = "BTreeMap::is_empty",
        deserialize_with = "super::unique_map"
    )]
    pub bindings: crate::mapping::Bindings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PresetKind {
    #[default]
    Performance,
    Lighting,
    Mapping,
}

impl PresetKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Performance => "Performance",
            Self::Lighting => "Lighting",
            Self::Mapping => "Key Mapping",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "scope", rename_all = "snake_case", deny_unknown_fields)]
pub enum PerformanceScope {
    All {
        settings: Performance,
    },
    PerKey {
        #[serde(deserialize_with = "super::unique_map")]
        keys: BTreeMap<String, Performance>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Performance {
    pub actuation_mm: f32,
    pub deadzone_mm: f32,
    /// None explicitly disables RT when this performance group is applied.
    pub rapid_trigger: Option<Trigger>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Trigger {
    pub press_mm: f32,
    pub release_mm: f32,
}

/// Chromatic bases with independently traced strip coverage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OuterPalette {
    AcidMode,
    Rainbow,
    GloriousMode,
    HeartbeatSensor,
}

impl OuterPalette {
    pub fn linked(self) -> super::PaletteEffect {
        match self {
            Self::AcidMode => super::PaletteEffect::AcidMode,
            Self::Rainbow => super::PaletteEffect::Rainbow,
            Self::GloriousMode => super::PaletteEffect::GloriousMode,
            Self::HeartbeatSensor => super::PaletteEffect::HeartbeatSensor,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OuterPaletteSettings {
    pub effect: OuterPalette,
    pub speed: u8,
}

/// Custom-color animations whose strip coordinates are known.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OuterEffect {
    Wave1,
    Wave2,
    SpiralingWave,
    Matrix2,
    Matrix3,
    Pingpong,
    DigitalTimes,
    Kamehemeha,
    RippleGraff,
    FastRunWithoutTrace,
}

impl OuterEffect {
    pub const ALL: [Self; 10] = [
        Self::Wave1,
        Self::Wave2,
        Self::SpiralingWave,
        Self::Matrix2,
        Self::Matrix3,
        Self::Pingpong,
        Self::DigitalTimes,
        Self::Kamehemeha,
        Self::RippleGraff,
        Self::FastRunWithoutTrace,
    ];

    pub fn reactive(self) -> bool {
        matches!(self, Self::RippleGraff | Self::FastRunWithoutTrace)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Wave1 => super::WaveEffect::Wave1.label(),
            Self::Wave2 => super::WaveEffect::Wave2.label(),
            Self::SpiralingWave => super::PatternEffect::SpiralingWave.label(),
            Self::Matrix2 => super::PatternEffect::Matrix2.label(),
            Self::Matrix3 => super::PatternEffect::Matrix3.label(),
            Self::Pingpong => super::PatternEffect::Pingpong.label(),
            Self::DigitalTimes => super::PatternEffect::DigitalTimes.label(),
            Self::Kamehemeha => super::PatternEffect::Kamehemeha.label(),
            Self::RippleGraff => super::ReactiveEffect::RippleGraff.label(),
            Self::FastRunWithoutTrace => super::PatternEffect::FastRunWithoutTrace.label(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OuterEffectSettings {
    pub effect: OuterEffect,
    pub speed: u8,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "scope", rename_all = "snake_case", deny_unknown_fields)]
pub enum PresetLighting {
    Off {},
    GloriousMode {
        brightness: u8,
        speed: u8,
    },
    AcidMode {
        brightness: u8,
        speed: u8,
    },
    Rainbow {
        brightness: u8,
        speed: u8,
    },
    HeartbeatSensor {
        brightness: u8,
        speed: u8,
    },
    Surmount {
        color: Color,
        speed: u8,
    },
    /// One onboard effect shared by the keybed, both side strips and badge.
    #[serde(alias = "keybed_breathing")]
    LinkedBreathing {
        color: Color,
        speed: u8,
    },
    Wave1 {
        color: Color,
        speed: u8,
    },
    Wave2 {
        color: Color,
        speed: u8,
    },
    SpiralingWave {
        color: Color,
        speed: u8,
    },
    Matrix2 {
        color: Color,
        speed: u8,
    },
    Matrix3 {
        color: Color,
        speed: u8,
    },
    FastRunWithoutTrace {
        color: Color,
        speed: u8,
    },
    DigitalTimes {
        color: Color,
        speed: u8,
    },
    Kamehemeha {
        color: Color,
        speed: u8,
    },
    Pingpong {
        color: Color,
        speed: u8,
    },
    RippleGraff {
        color: Color,
        speed: u8,
    },
    PassWithoutTrace {
        color: Color,
        speed: u8,
    },
    /// Store user colors. Generate the complete keybed only for preview or explicit Apply.
    StaticComposition {
        keybed: Color,
        outer: Color,
        /// No animation means solid. Select at most one animation. Zero is the slowest Breathing speed.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        outer_breathing_speed: Option<u8>,
        /// Keep outer.rgb for switching back from built-in colors.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        outer_palette: Option<OuterPaletteSettings>,
        // Preserve the original Wave preset field for custom-color animations.
        #[serde(
            rename = "outer_wave",
            default,
            skip_serializing_if = "Option::is_none"
        )]
        outer_effect: Option<OuterEffectSettings>,
        #[serde(deserialize_with = "super::unique_map")]
        keys: BTreeMap<String, KeyOverride>,
    },
    /// Separate packet targets. Visible zone independence is not established.
    Zones {
        keybed: Option<Color>,
        side: Option<Color>,
    },
    Solid {
        color: Color,
    },
    /// A complete per-key override table, not a patch of unknown onboard colors.
    PerKey {
        #[serde(deserialize_with = "super::unique_map")]
        keys: BTreeMap<String, KeyOverride>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Color {
    pub rgb: [u8; 3],
    pub brightness: u8,
}

/// A stored key or badge override. The absence of an entry releases the slot.
/// Only overrides can request the shared breathing envelope.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KeyOverride {
    pub rgb: [u8; 3],
    pub brightness: u8,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub breathing: bool,
}

impl From<Color> for KeyOverride {
    fn from(color: Color) -> Self {
        Self {
            rgb: color.rgb,
            brightness: color.brightness,
            breathing: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Assignment {
    pub preset_id: String,
    /// Zero based, same as existing protocol/profile storage.
    pub layer: u8,
}

impl Preset {
    pub fn empty(name: impl Into<String>, layout: KeyboardLayout) -> Self {
        Self {
            kind: PresetKind::Performance,
            name: name.into(),
            description: String::new(),
            layout,
            performance: None,
            input_latency_ms: None,
            polling_rate_hz: None,
            lighting: None,
            bindings: Default::default(),
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        self.validate_kind()?;
        if self.name.trim().is_empty()
            || self.name.len() > 128
            || self.name.chars().any(char::is_control)
        {
            return Err("Preset name must contain 1–128 bytes without control characters".into());
        }
        if self.description.len() > 4096 {
            return Err("Preset description exceeds 4096 bytes".into());
        }
        super::preset_plan(self, 0, 0).map(|_| ())
    }

    pub fn validate_kind(&self) -> Result<(), String> {
        if self.kind != PresetKind::Mapping && !self.bindings.is_empty() {
            return Err("Only mapping presets may contain bindings".into());
        }
        match self.kind {
            PresetKind::Mapping
                if self.lighting.is_some()
                    || self.polling_rate_hz.is_some()
                    || self.performance.is_some()
                    || self.input_latency_ms.is_some() =>
            {
                Err("Mapping presets cannot include lighting or performance".into())
            }
            PresetKind::Performance if self.lighting.is_some() => {
                Err("Performance presets cannot contain lighting".into())
            }
            PresetKind::Lighting
                if self.performance.is_some()
                    || self.input_latency_ms.is_some()
                    || self.polling_rate_hz.is_some() =>
            {
                Err("Lighting presets cannot contain performance, latency or polling".into())
            }
            _ => Ok(()),
        }
    }
}

/// Editable starting points with no polling or lighting changes.
pub fn starters() -> BTreeMap<String, Preset> {
    [("fps", "FPS", 1.0, true), ("moba", "MOBA", 1.5, false), ("mmo", "MMO", 2.0, false),
     ("gaming", "General gaming", 1.5, false), ("typing", "Typing", 2.0, false)]
        .into_iter().map(|(id, name, actuation_mm, rt)| {
            let mut preset = Preset::empty(name, KeyboardLayout::Iso);
            let rationale = match id {
                "fps" => "WASD only: conservative 1.0 mm actuation and 0.3 mm RT; all other keys unchanged.",
                "moba" => "All keys: 1.5 mm with RT off to reduce accidental ability inputs.",
                "mmo" => "All keys: 2.0 mm with RT off for deliberate action-bar presses and stable holds.",
                "typing" => "All keys: 2.0 mm with RT off for a conventional, less sensitive typing baseline.",
                _ => "All keys: 1.5 mm with RT off for a balanced starting point.",
            };
            preset.description = format!("{rationale} Deadzone retains CORE's 3.7 parameter. Latency uses the existing 2 ms label (same encoding as 0; not measured latency). Editable, not hardware-validated or universally optimal.");
            preset.performance = Some(PerformanceScope::All { settings: Performance {
                actuation_mm, deadzone_mm: 3.7,
                rapid_trigger: rt.then_some(Trigger { press_mm: 0.3, release_mm: 0.3 }),
            }});
            preset.input_latency_ms = Some(2);
            if id == "fps" {
                preset.performance = Some(PerformanceScope::PerKey { keys: ["KeyW", "KeyA", "KeyS", "KeyD"].into_iter().map(|key| (key.into(), Performance { actuation_mm: 1.0, deadzone_mm: 3.7, rapid_trigger: Some(Trigger { press_mm: 0.3, release_mm: 0.3 }) })).collect() });
            }
            (id.into(), preset)
        }).collect()
}
