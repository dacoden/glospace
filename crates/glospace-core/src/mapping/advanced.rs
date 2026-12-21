// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
//! Compound local bindings. One logical intent, four records, one separate
//! active-context mode. No transport or ownership inferred from these bytes.
use super::{source, Action, Change, KeyboardLayout};
use glospace_protocol::mapping::{
    advanced::{dks::Dks, Bundle, Mode},
    Page, Position,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToggleStyle {
    Hold,
    Retrigger,
}
impl ToggleStyle {
    pub fn label(self) -> &'static str {
        match self {
            Self::Hold => "Hold",
            Self::Retrigger => "Retrigger",
        }
    }
}

/// CORE KeyCodeMapping entries with a nonzero, unambiguous single keyboard
/// usage. This deliberately excludes the mouse aliases, Super and ISO gaps.
pub fn supported(usage: u8) -> bool {
    matches!(usage, 4..=49 | 51..=97 | 224..=226 | 228..=230)
}

pub fn choices() -> impl Iterator<Item = (u8, &'static str)> {
    Action::choices().filter_map(|(a, _, label)| match a {
        Action::Keyboard {
            usage,
            modifier: None,
        } if supported(usage) => Some((usage, label)),
        _ => None,
    })
}

/// The host puts the original trigger usage in Toggle bank one. Derive
/// from the physical key ID, never a legend or the current assignment.
pub fn base_usage(key: &str) -> Option<u8> {
    source(KeyboardLayout::Iso, key)?;
    Some(match key {
        "Enter" => 40,
        "Escape" => 41,
        "Backspace" => 42,
        "Tab" => 43,
        "Space" => 44,
        "Minus" => 45,
        "Equal" => 46,
        "BracketLeft" => 47,
        "BracketRight" => 48,
        "Semicolon" => 51,
        "Quote" => 52,
        "Backquote" => 53,
        "Comma" => 54,
        "Period" => 55,
        "Slash" => 56,
        "CapsLock" => 57,
        "PageUp" => 75,
        "Delete" => 76,
        "End" => 77,
        "PageDown" => 78,
        "ArrowRight" => 79,
        "ArrowLeft" => 80,
        "ArrowDown" => 81,
        "ArrowUp" => 82,
        "ControlLeft" => 224,
        "ShiftLeft" => 225,
        "AltLeft" => 226,
        "ShiftRight" => 229,
        "AltRight" => 230,
        "Digit0" => 39,
        _ if key.starts_with("Key") => key.as_bytes()[3] - b'A' + 4,
        _ if key.starts_with("Digit") => key.as_bytes()[5] - b'1' + 30,
        _ if key.starts_with('F') => 57 + key[1..].parse::<u8>().ok()?,
        _ => return None,
    })
}

fn record(usage: u8) -> Result<[u8; 4], String> {
    if !supported(usage) {
        return Err("Select a supported single keyboard key".into());
    }
    Action::Keyboard {
        usage,
        modifier: None,
    }
    .encode()
    .ok_or_else(|| "Unknown key".into())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stroke {
    pub usage: u8,
    pub continuous: bool,
}

fn dks_bundle(threshold: u16, stages: [Option<Stroke>; 4]) -> Result<Bundle, String> {
    if stages[..2] == [None, None] {
        return Err("Choose at least one press action".into());
    }
    let mut banks = [[0; 4]; 4];
    let mut phases = [0; 4];
    for (i, stage) in stages.into_iter().enumerate() {
        let Some(stroke) = stage else { continue };
        if stages[..i]
            .iter()
            .flatten()
            .any(|s| s.usage == stroke.usage)
        {
            return Err("Use a different output for each stage to avoid shared releases".into());
        }
        if i == 3 && stroke.continuous {
            return Err("Final release supports a single action only".into());
        }
        banks[i] = record(stroke.usage)?;
        phases[i] = if stroke.continuous { 2 } else { 1 };
    }
    let dks = Dks::new(threshold, phases).ok_or("Choose a threshold from 0.5 to 2.5 mm")?;
    Ok(Bundle {
        banks,
        mode: Mode::Dks(dks),
    })
}

impl Action {
    /// Shared validation for GUI group edits, imports, saved contexts and plans.
    pub fn plan_for(self, layout: KeyboardLayout, key: &str) -> Result<Option<Bundle>, String> {
        if source(layout, key).is_none() {
            return Err(format!("Reserved or unavailable key: {key}"));
        }
        let (first, second, mode) = match self {
            Self::Dks {
                threshold_hundredths,
                stages,
            } => {
                if layout != KeyboardLayout::Iso {
                    return Err("Dynamic Keystrokes require the wired ISO layout".into());
                }
                return dks_bundle(threshold_hundredths, stages).map(Some);
            }
            Self::ModTap {
                tap,
                hold,
                timeout_ms,
            } => (
                hold,
                tap,
                Mode::mod_tap(timeout_ms).ok_or("Hold threshold must be 10–1000 ms")?,
            ),
            Self::Toggle { usage, style } => (
                usage,
                base_usage(key).ok_or_else(|| format!("Toggle has no confirmed base for {key}"))?,
                match style {
                    ToggleStyle::Hold => Mode::Hold,
                    ToggleStyle::Retrigger => Mode::Retrigger,
                },
            ),
            Self::Macro { .. } => return Ok(None),
            _ if self.encode().is_some() => return Ok(None),
            _ => return Err("Unsupported mapping action".into()),
        };
        if layout != KeyboardLayout::Iso {
            return Err("Advanced actions require the wired ISO layout".into());
        }
        Ok(Some(Bundle {
            banks: [record(first)?, record(second)?, [0; 4], [0; 4]],
            mode,
        }))
    }

    /// Canonical inverse for an associated mode and four records. The
    /// requested sub-step is unrecoverable. Keep unknown source data intact.
    pub fn decode_advanced(key: &str, data: &Bundle) -> Option<Self> {
        let first = data.banks[0][2];
        let action = match data.mode {
            Mode::Dks(dks) => Self::Dks {
                threshold_hundredths: (u16::from(dks.threshold) + 1) * 10,
                stages: std::array::from_fn(|i| {
                    (dks.phases[i] != 0).then_some(Stroke {
                        usage: data.banks[i][2],
                        continuous: dks.phases[i] == 2,
                    })
                }),
            },
            Mode::ModTap { units } => Self::ModTap {
                tap: data.banks[1][2],
                hold: first,
                timeout_ms: u16::from(units) * 10,
            },
            Mode::Hold => Self::Toggle {
                usage: first,
                style: ToggleStyle::Hold,
            },
            Mode::Retrigger => Self::Toggle {
                usage: first,
                style: ToggleStyle::Retrigger,
            },
        };
        (action.plan_for(KeyboardLayout::Iso, key).ok()?? == *data).then_some(action)
    }
}

pub(super) fn description(change: &Change, bundle: Bundle) -> String {
    let behavior = match bundle.mode {
        Mode::Dks(dks) => {
            let Action::Dks {
                threshold_hundredths,
                ..
            } = change.action
            else {
                return "Inconsistent DKS proposal".into();
            };
            let steps = dks.phases.map(|phase| match phase {
                1 => "single",
                2 => "continuous",
                _ => "preserve record, inactive",
            });
            return format!("{} → {} · {:.2} mm requested → {:.1} mm nominal (code {}) · slot {} · 0x13 banks 0–3 in press / deep press / deep release / final release order: {}. Then active 0x1A mode 2, RT off, bottom code 36. Fast travel can skip phases. Continuous deep press may miss release.",
                change.key, change.action.label(), f32::from(threshold_hundredths)/100., f32::from(dks.threshold+1)/10., dks.threshold, change.position.slot(), steps.join(" / "));
        }
        Mode::ModTap { .. } => "tap on qualifying return travel",
        Mode::Hold => "short return can latch until another press",
        Mode::Retrigger => "short return can repeatedly pulse until another press",
    };
    let (Some(ticks), Some(activation)) = (
        bundle.mode.hold_ticks(),
        bundle.mode.activation(change.position),
    ) else {
        return "Invalid advanced binding position".into();
    };
    format!(
        "{} → {} · slot {} · 0x13 banks 0–3 {:02X?}, then 0x1A mode {} · hold from {ticks} ticks (~{} ms), {behavior}.",
        change.key, change.action.label(), change.position.slot(), bundle.banks, activation[3], ticks * 2
    )
}

/// Evidence for one key in the offline model. A page is associated by
/// the fixture, never by inferring an echoed address from a device reply.
/// Entries must be supplied in actual order, without sorting or retries.
#[derive(Clone, Copy, Debug)]
pub enum Observation {
    Bank {
        active: Position,
        at: Position,
        page: [u8; 64],
    },
    ModeSent {
        active: Position,
        report: [u8; 64],
    },
    Failed,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Progress {
    pub matched_banks: usize,
    pub mode_sent: bool,
    pub failed: bool,
}

impl Change {
    /// Compare a single proposed replacement against a complete ordinary-key
    /// baseline and a prefix of offline outcomes. The baseline must include
    /// independent confirmation of ordinary HE mode at the active primary
    /// position. No device API currently supplies this evidence.
    pub fn assess_advanced(
        &self,
        ordinary_active: Option<Position>,
        pages: &BTreeMap<Page, [u8; 64]>,
        observations: &[Observation],
    ) -> Result<Progress, &'static str> {
        let primary = self.position;
        if ordinary_active != Some(primary) {
            return Err("Missing active target or ordinary HE evidence");
        }
        let bundle = self.advanced.ok_or("Not a compound binding")?;
        let activation = bundle
            .mode
            .activation(primary)
            .ok_or("Invalid activation")?;
        if self
            .action
            .plan_for(KeyboardLayout::Iso, &self.key)
            .ok()
            .flatten()
            != Some(bundle)
            || source(KeyboardLayout::Iso, &self.key) != Some(primary.slot())
        {
            return Err("Inconsistent action or source");
        }
        let mut expected = [[0; 64]; 4];
        for (i, page) in expected.iter_mut().enumerate() {
            let at = primary.in_bank(i as u8).ok_or("Invalid bank")?;
            *page = *pages.get(&at.page).ok_or("Missing original page")?;
            let old = at.record(page).ok_or("Missing original record")?;
            if (i == 0 && matches!(Action::decode(old), Action::Opaque { .. }))
                || (i != 0 && old != [0; 4])
            {
                return Err("Preserve unknown or multifunction original");
            }
        }
        let patches: Vec<_> = bundle.patches().collect();
        for &(bank, record) in &patches {
            let offset = primary.byte_offset();
            expected[usize::from(bank)][offset..offset + 4].copy_from_slice(&record);
        }

        let mut result = Progress::default();
        for (i, obs) in observations.iter().enumerate() {
            match obs {
                Observation::Bank { active, at, page }
                    if i < patches.len()
                        && *active == primary
                        && Some(*at) == primary.in_bank(patches[i].0)
                        && *page == expected[usize::from(patches[i].0)] =>
                {
                    result.matched_banks += 1
                }
                Observation::ModeSent { active, report }
                    if i == patches.len() && *active == primary && *report == activation =>
                {
                    result.mode_sent = true
                }
                _ => {
                    result.failed = true;
                    break;
                }
            }
        }
        Ok(result)
    }
}

#[cfg(test)]
mod tests;

/// Shared HE planes must be resolved before combining saved intentions.
/// A standalone Performance edit leaves the local mapping intact. These
/// conflicts describe intent only and cannot establish the onboard mode.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HeConflict {
    ReplaceMode,
    EnableDksRapidTrigger,
    SharedTravel,
}

impl HeConflict {
    pub fn detail(self) -> &'static str {
        match self {
            Self::ReplaceMode => "Per-key Performance replaces the advanced mode.",
            Self::EnableDksRapidTrigger => "Global Rapid Trigger can set the DKS rapid flag. Turning global RT off may leave the flag set.",
            Self::SharedTravel => "Global Performance shares travel and deadzone fields with this binding.",
        }
    }
}

pub fn he_conflicts<'a>(
    bindings: &'a super::Bindings,
    performance: Option<&'a crate::presets::PerformanceScope>,
) -> impl Iterator<Item = (&'a str, HeConflict)> {
    use crate::presets::PerformanceScope;
    bindings.iter().filter_map(move |(key, action)| {
        if !matches!(
            action,
            Action::Dks { .. } | Action::Toggle { .. } | Action::ModTap { .. }
        ) {
            return None;
        }
        let conflict = match performance? {
            PerformanceScope::PerKey { keys } if keys.contains_key(key) => HeConflict::ReplaceMode,
            PerformanceScope::PerKey { .. } => return None,
            PerformanceScope::All { settings }
                if settings.rapid_trigger.is_some() && matches!(action, Action::Dks { .. }) =>
            {
                HeConflict::EnableDksRapidTrigger
            }
            PerformanceScope::All { .. } => HeConflict::SharedTravel,
        };
        Some((key.as_str(), conflict))
    })
}
