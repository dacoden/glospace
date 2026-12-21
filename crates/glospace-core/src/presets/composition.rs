// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
//! One shared base under a complete wired ISO override table.
use super::{
    BuiltinPreview, Color, KeyOverride, OuterEffect, OuterEffectSettings, OuterPaletteSettings,
    PatternEffect, Preset, PresetKind, PresetLighting, ReactiveEffect, WaveEffect,
};
use crate::{
    keymap::{keybed, ISO_BADGE_LED},
    model::{KeyboardLayout, LightingTarget},
    HardwareOperation,
};
use glospace_protocol::{BaseBrightness, BreathingPreview, PerKeyLighting};
use std::collections::BTreeMap;

impl Preset {
    /// Start from an empty or per-key Lighting preset, or edit the two defaults.
    /// Never replace an unrelated draft or infer an override from its RGB value.
    pub fn set_composition(&mut self, keybed: Color, outer: Color) -> Result<(), String> {
        if self.kind != PresetKind::Lighting || self.layout != KeyboardLayout::Iso {
            return Err("Static composition requires an ISO Lighting preset".into());
        }
        let (keys, outer_breathing_speed, outer_palette, outer_effect) = match &self.lighting {
            None => (BTreeMap::new(), None, None, None),
            Some(PresetLighting::PerKey { keys }) => (keys.clone(), None, None, None),
            Some(PresetLighting::StaticComposition {
                keys,
                outer_breathing_speed,
                outer_palette,
                outer_effect,
                ..
            }) => (
                keys.clone(),
                *outer_breathing_speed,
                *outer_palette,
                *outer_effect,
            ),
            _ => return Err("Choose an empty, per-key or static composition preset".into()),
        };
        CompositionPreview::new(
            &keybed,
            &outer,
            outer_breathing_speed,
            outer_palette,
            outer_effect,
            &keys,
        )?;
        self.lighting = Some(PresetLighting::StaticComposition {
            keybed,
            outer,
            outer_breathing_speed,
            outer_palette,
            outer_effect,
            keys,
        });
        Ok(())
    }
}

pub struct ComposedKey {
    pub rgb: [u8; 3],
    pub custom: bool,
    // Preserve unscaled input for the ordinary per-key encoder.
    source: KeyOverride,
}

pub(super) const BREATHING_NOTE: &str =
    "Per-key Breathing · keys and badge pulse together with individual peak colors. Shared timing observed over solid and Digital Times. Other combinations are inferred. Off masks overrides.";

impl KeyOverride {
    pub(super) fn wire(&self, physical_key_id: u8) -> PerKeyLighting {
        let [red, green, blue] = self.rgb;
        PerKeyLighting {
            physical_key_id,
            red,
            green,
            blue,
            brightness_percent: self.brightness,
            breathing: self.breathing,
        }
    }
}

impl ComposedKey {
    pub(super) fn from_override(source: &KeyOverride) -> Result<Self, String> {
        Ok(Self {
            rgb: PerKeyLighting::scale_rgb(source.rgb, source.brightness)
                .map_err(|e| e.to_string())?,
            custom: true,
            source: source.clone(),
        })
    }

    pub(super) fn wire(&self, id: u8) -> PerKeyLighting {
        self.source.wire(id)
    }

    pub fn breathing(&self) -> bool {
        self.source.breathing
    }

    /// LED 6d5c–6db8. All mode-2 slots sample a single triangular gain.
    /// The argument is a shared service tick, independent of base speed.
    pub fn sample(&self, tick: u32) -> [u8; 3] {
        if !self.breathing() {
            return self.rgb;
        }
        let gain = (tick / 20 % 200).abs_diff(100);
        self.rgb.map(|v| (u32::from(v) * gain / 100) as u8)
    }

    pub(super) fn description(&self, name: &str) -> String {
        let [r, g, b] = self.rgb;
        let mode = if self.breathing() {
            "Breathing peak · mode 2"
        } else {
            "steady · mode 1"
        };
        format!("Custom {name} #{r:02X}{g:02X}{b:02X} · {mode}")
    }
}

pub struct CompositionPreview {
    pub keys: BTreeMap<&'static str, ComposedKey>,
    pub keybed_rgb: [u8; 3],
    /// Stored solid or peak animated color. Inactive for built-in palettes.
    pub outer_rgb: [u8; 3],
    outer_input_rgb: [u8; 3],
    pub outer_level: BaseBrightness,
    pub breathing: Option<BreathingPreview>,
    palette: Option<BuiltinPreview>,
    animation: Option<(OuterEffect, u8, HardwareOperation)>,
    /// None exposes the badge coordinate of the shared base.
    pub badge: Option<ComposedKey>,
}

fn scaled(color: &Color) -> Result<[u8; 3], String> {
    PerKeyLighting::scale_rgb(color.rgb, color.brightness).map_err(|e| e.to_string())
}

impl OuterEffectSettings {
    // Reuse linked previews so wire encoding, bounds and quantization cannot diverge.
    fn encode(self, outer: &Color) -> Result<(OuterEffect, u8, HardwareOperation), String> {
        let (rgb, level, speed) = (outer.rgb, outer.brightness, self.speed);
        let (effective, op) =
            match self.effect {
                OuterEffect::Wave1 | OuterEffect::Wave2 => {
                    let wave = if self.effect == OuterEffect::Wave1 {
                        WaveEffect::Wave1
                    } else {
                        WaveEffect::Wave2
                    };
                    wave.preview(rgb, level, speed)
                        .map(|p| (p.effective_speed(), HardwareOperation::SetWaveLighting(p)))
                }
                OuterEffect::RippleGraff => ReactiveEffect::RippleGraff
                    .preview(rgb, level, speed)
                    .map(|p| {
                        (
                            p.effective_speed(),
                            HardwareOperation::SetReactiveLighting(p),
                        )
                    }),
                effect => {
                    let pattern = match effect {
                        OuterEffect::SpiralingWave => PatternEffect::SpiralingWave,
                        OuterEffect::Matrix2 => PatternEffect::Matrix2,
                        OuterEffect::Matrix3 => PatternEffect::Matrix3,
                        OuterEffect::Pingpong => PatternEffect::Pingpong,
                        OuterEffect::DigitalTimes => PatternEffect::DigitalTimes,
                        OuterEffect::Kamehemeha => PatternEffect::Kamehemeha,
                        OuterEffect::FastRunWithoutTrace => PatternEffect::FastRunWithoutTrace,
                        _ => return Err("Unsupported outer pattern".into()),
                    };
                    pattern.preview(rgb, level, speed).map(|p| {
                        (
                            p.effective_speed(),
                            HardwareOperation::SetPatternLighting(p),
                        )
                    })
                }
            }
            .map_err(|e| e.to_string())?;
        Ok((self.effect, effective, op))
    }
}

impl CompositionPreview {
    pub(super) fn new(
        default: &Color,
        outer: &Color,
        speed: Option<u8>,
        palette: Option<OuterPaletteSettings>,
        effect: Option<OuterEffectSettings>,
        custom: &BTreeMap<String, KeyOverride>,
    ) -> Result<Self, String> {
        if [speed.is_some(), palette.is_some(), effect.is_some()]
            .into_iter()
            .filter(|on| *on)
            .count()
            > 1
        {
            return Err("Select only one outer animation".into());
        }
        let animation = effect.map(|settings| settings.encode(outer)).transpose()?;
        let palette = palette
            .map(|p| p.effect.linked().preview(outer.brightness, p.speed))
            .transpose()
            .map_err(|e| e.to_string())?;
        let breathing = speed
            .map(|s| BreathingPreview::new(outer.rgb, outer.brightness, s))
            .transpose()
            .map_err(|e| e.to_string())?;
        let keybed_rgb = scaled(default)?;
        let outer_level = BaseBrightness::from_core(outer.brightness).map_err(|e| e.to_string())?;
        // RF 95d8/9638 maps exact base white to B4 on all three channels.
        // LED 2e1c truncates after multiplication. No optical calibration.
        let base = if outer.rgb == [255; 3] {
            [180; 3]
        } else {
            outer.rgb
        };
        let outer_rgb = base.map(|c| (u16::from(c) * u16::from(outer_level.gain()) / 100) as u8);
        let mut keys: BTreeMap<_, _> = keybed(KeyboardLayout::Iso)
            .map(|(name, _)| {
                (
                    name,
                    ComposedKey {
                        rgb: keybed_rgb,
                        custom: false,
                        source: default.clone().into(),
                    },
                )
            })
            .collect();
        let mut badge = None;
        for (name, color) in custom {
            let entry = ComposedKey::from_override(color)?;
            if name == "Badge" {
                badge = Some(entry);
            } else {
                *keys
                    .get_mut(name.as_str())
                    .ok_or_else(|| format!("Unknown ISO key: {name}"))? = entry;
            }
        }
        Ok(Self {
            keys,
            keybed_rgb,
            outer_rgb,
            outer_level,
            outer_input_rgb: outer.rgb,
            breathing,
            palette,
            animation,
            badge,
        })
    }

    pub fn outer_effect(&self) -> Option<(OuterEffect, u8)> {
        self.animation
            .as_ref()
            .map(|(effect, speed, _)| (*effect, *speed))
    }

    pub fn outer_palette(&self) -> Option<(super::PaletteEffect, u8)> {
        let p = self.palette?;
        Some((p.palette()?, p.effective_parameters()?.1))
    }

    pub fn has_breathing_overrides(&self) -> bool {
        self.keys
            .values()
            .chain(self.badge.iter())
            .any(ComposedKey::breathing)
    }

    pub fn apply_warning(&self) -> Option<String> {
        self.palette?.validate_apply().err()
    }

    pub(super) fn into_operations(self) -> Result<Vec<HardwareOperation>, String> {
        if let Some(reason) = self.apply_warning() {
            return Err(reason);
        }
        // Expand only the validated physical layout, never arbitrary host slots.
        let mut keys = Vec::with_capacity(82);
        let mut seen = std::collections::BTreeSet::new();
        for (name, id) in keybed(KeyboardLayout::Iso) {
            if id >= 90 || id == ISO_BADGE_LED || !seen.insert(id) {
                return Err("Invalid ISO composition slot".into());
            }
            let key = self.keys.get(name).ok_or("Missing ISO composition key")?;
            keys.push(key.wire(id));
        }
        if keys.len() != 81 || self.keys.len() != keys.len() {
            return Err("Expected exactly 81 ISO keys".into());
        }
        if let Some(badge) = &self.badge {
            keys.push(badge.wire(ISO_BADGE_LED));
        }
        let table = HardwareOperation::SetPerKeyLighting { keys };
        // All verified animations start after a complete override table.
        // Never start the animation if the table write or second active check fails.
        if let Some((_, _, op)) = self.animation {
            op.validate()?;
            return Ok(vec![table, op]);
        }
        if let Some(effect) = self.breathing {
            return Ok(vec![table, HardwareOperation::SetLinkedBreathing(effect)]);
        }
        if let Some(p) = self.palette {
            return Ok(vec![table, HardwareOperation::SetBuiltinLighting(p)]);
        }
        // 07 selects the shared solid. Linked Both would clear the modes and
        // send 08 unnecessarily. Let the guarded preset transaction check
        // the active profile/layer again before the complete table replacement.
        let [red, green, blue] = self.outer_input_rgb;
        Ok(vec![
            HardwareOperation::SetZoneLighting {
                target: LightingTarget::Keybed,
                red,
                green,
                blue,
                brightness_percent: self.outer_level.core_percent(),
            },
            table,
        ])
    }

    pub(super) fn descriptions(&self) -> Vec<String> {
        let hex = |[r, g, b]: [u8; 3]| format!("#{r:02X}{g:02X}{b:02X}");
        let zones = if self.badge.is_some() {
            "both strips"
        } else {
            "both strips and badge"
        };
        let mut lines = vec![
            if self.has_breathing_overrides() {
                BREATHING_NOTE.into()
            } else {
                "Static keybed · wired ISO · estimated RGB before lock indicators.".into()
            },
            if let Some((effect, speed)) = self.outer_palette() {
                format!(
                    "Outer {} ({zones}) · built-in colors · CORE level {}/20 · gain {}% · effective speed {speed}%. Saved outer RGB is inactive.",
                    effect.label(), self.outer_level.level(), self.outer_level.gain()
                )
            } else {
                format!(
                    "Shared base ({zones}) {} → estimated peak {} · CORE level {}/20 · gain {}%.",
                    hex(self.outer_input_rgb),
                    hex(self.outer_rgb),
                    self.outer_level.level(),
                    self.outer_level.gain()
                )
            },
            format!(
                "{} generated keys {} · custom keys take precedence",
                self.keys.values().filter(|k| !k.custom).count(),
                hex(self.keybed_rgb)
            ),
        ];
        for (name, key) in &self.keys {
            if key.custom {
                lines.push(key.description(name));
            }
        }
        if let Some(badge) = &self.badge {
            lines.push(format!(
                "{} · lighting slot {ISO_BADGE_LED} · separate from both strips.",
                badge.description("Badge")
            ));
        }
        let animated = if let Some((effect, speed)) = self.outer_effect() {
            lines.push(format!(
                "Outer {} · effective speed {speed}%.",
                effect.label()
            ));
            if effect.reactive() {
                lines.push("Strips dark at idle. S reached both strips during the test. Other triggers may differ.".into());
            }
            Some(effect.label())
        } else {
            self.outer_palette().map(|(p, _)| p.label())
        };
        if let Some(reason) = self.apply_warning() {
            if let Some(effect) = self.breathing {
                lines.push(format!(
                    "Outer Breathing · effective speed {}%.",
                    effect.effective_speed()
                ));
            }
            lines.push(reason);
            return lines;
        }
        if let Some(label) = animated {
            let badge_note = if self.badge.is_none() {
                "The unpinned badge is expected to follow its own base coordinate."
            } else if self.badge.as_ref().is_some_and(ComposedKey::breathing) {
                "Badge follows the shared override pulse."
            } else {
                "Badge stays steady."
            };
            lines.push(format!(
                "Manual Apply replaces the entire override table (9 color + 3 mode pages), then starts outer {label} (07). Both strips animated behind steady overrides. {badge_note}"
            ));
        } else if let Some(effect) = self.breathing {
            lines.push(format!("Manual Apply replaces the entire override table (9 color + 3 mode pages), then starts outer Breathing (07), effective speed {}%.", effect.effective_speed()));
        } else {
            lines.push("Manual Apply sends one shared solid (07), then replaces the entire override table (9 color + 3 mode pages).".into());
        }
        lines.push("Overrides can hide later animations. Off masks overrides. Linked solid Both clears them. Per-key Apply replaces them.".into());
        lines
    }
}
