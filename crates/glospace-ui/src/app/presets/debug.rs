// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
//! Diagnostics consume the same validated snapshot as the button. No worker or I/O.
use super::{GloSpaceApp, Preset, PresetLighting};
use crate::model::{mm_to_actuation_fw, mm_to_deadzone_fw, mm_to_rapid_trigger_fw, BaseBrightness};
use eframe::egui;
use glospace_core::HardwareOperation as Op;

pub(super) fn panel(
    ui: &mut egui::Ui,
    app: &GloSpaceApp,
    preset: &Preset,
    plan: &Result<Vec<Op>, String>,
    blocked: Option<&str>,
) {
    let (Some(d), Some((id, p, l))) = (app.selected_descriptor(), app.editor_context()) else {
        return;
    };
    let active = app.hardware_profiles.get(&id).map_or_else(
        || "unknown".into(),
        |(p, l)| format!("P{} / L{}", p + 1, l + 1),
    );
    let can_apply = glospace_core::shared_solid::enabled();
    ui.strong(if can_apply {
        "Planned operations"
    } else {
        "Planned operations · offline preview"
    });
    ui.label(format!(
        "{} · {:04X}:{:04X} · {} · {}",
        d.name, d.vendor_id, d.product_id, id, d.layout
    ));
    ui.label(format!(
        "{} · {} · target P{} / L{} · active {active}",
        preset.name,
        preset.layout.label(),
        p + 1,
        l + 1
    ));
    if preset.kind == super::PresetKind::Mapping {
        if let Ok(review) =
            glospace_core::planner::Planner::new(&app.config, &id, (p as u8, l as u8))
                .and_then(|planner| planner.review(preset))
        {
            for line in review.descriptions().into_iter().skip(1) {
                ui.label(line);
            }
        }
        ui.small("Offline comparison only. The firmware rewrites groups of eight records. No current bindings have been read or transmitted. Unknown originals, active modes and recovery must be verified before sending any changes.");
        if d.layout != preset.layout.label() {
            ui.label("Preset layout differs from the device.");
        }
        if app.hardware_profiles.get(&id) != Some(&(p, l)) {
            ui.label("The selected context is inactive or unconfirmed.");
        }
    }
    if preset.kind == super::PresetKind::Performance {
        ui.label(match &preset.performance {
            None => "Key travel unchanged".to_string(),
            Some(glospace_core::presets::PerformanceScope::All { .. }) => {
                "All keys on the target layer".into()
            }
            Some(glospace_core::presets::PerformanceScope::PerKey { keys }) => format!(
                "{} assigned keys on the target layer. Unassigned keys unchanged.",
                keys.len()
            ),
        });
        if preset.performance.is_some() {
            ui.small("Per-key travel writes can replace an onboard Mod Tap, Toggle or DKS mode. Saved mapping drafts stay separate.");
            ui.small("Actuation enables custom HE mode. Each affected key receives its complete travel settings, including Rapid Trigger or its disable state. Blue intensity indicates shorter travel. Teal with a dot marks Rapid Trigger.");
        }
        if preset.input_latency_ms.is_none() {
            ui.label("Input latency unchanged");
        }
        match preset.polling_rate_hz {
            None => {
                ui.label("Polling unchanged");
            }
            Some(hz) if app.sent_rates.get(&(id.clone(), p)) == Some(&hz) => {
                ui.label(format!(
                    "Polling {hz} Hz already sent on P{}. Omitted this time. No readback.",
                    p + 1
                ));
            }
            Some(hz) => {
                ui.label(format!(
                    "Requested polling {hz} Hz for P{} across layers. Firmware uses a shared slot and may affect other profiles.",
                    p + 1
                ));
            }
        }
        ui.small("125–1000 Hz are blocked. Only 2000, 4000 and 8000 Hz are permitted.");
    }
    if let Some(reason) = blocked {
        ui.label(format!("Blocked · {reason}"));
    }
    if let Ok(ops) = plan {
        for (index, op) in ops.iter().enumerate() {
            ui.label(format!("{}. {}", index + 1, summary(op)));
            if let Op::SetPerKeyLighting { keys } = op {
                ui.collapsing("Effective override colors", |ui| {
                    for key in keys {
                        if let Ok([r, g, b]) = crate::model::PerKeyLighting::scale_rgb(
                            [key.red, key.green, key.blue],
                            key.brightness_percent,
                        ) {
                            let mode = if key.breathing {
                                "Breathing peak"
                            } else {
                                "Steady"
                            };
                            ui.monospace(format!(
                                "Slot {} · {mode} #{r:02X}{g:02X}{b:02X}",
                                key.physical_key_id
                            ));
                        }
                    }
                });
            }
        }
        let table = ops
            .iter()
            .any(|op| matches!(op, Op::SetPerKeyLighting { .. }));
        let clear = ops.iter().any(|op| matches!(op, Op::SetLighting { .. }));
        if let Ok(Some(solid)) = glospace_core::planner::shared_solid(ops) {
            ui.small("One base report preserves key and badge overrides. Solid color can change across profiles using Solid. Brightness follows the active profile.");
            ui.monospace(format!("Base payload {:02X?}", &solid.payload()[..9]));
        } else if table {
            ui.small("Replaces all key and badge overrides. Omitted entries follow the base. Breathing overrides share one timing and phase.");
        } else if clear {
            ui.small("Linked solid clears key and badge overrides.");
        } else if matches!(preset.lighting, Some(PresetLighting::Off {})) {
            ui.small("Off temporarily masks key and badge overrides.");
        } else if preset.lighting.is_some() {
            ui.small("Key and badge overrides are preserved.");
        }
        if preset.lighting.is_some() {
            ui.small("Performance is unchanged. Preview timing, indicator overlays, color and persistence are unverified.");
        } else {
            ui.small("Lighting and omitted settings are unchanged. Travel codes are quantized. Latency labels 0 and 2 use the same encoding.");
        }
    }
    if let Some(scope) = &preset.lighting {
        requests(ui, scope);
        ui.small("Wired ISO observation · Caps Lock can flash the side strips in effect-dependent colors. In reactive modes flashing can persist after Caps Lock is switched off until another keypress. The preview excludes this indicator.");
    }
    ui.collapsing("Requested draft values", |ui| {
        if let Ok(json) = preset.to_json() {
            ui.monospace(json);
        }
    });
    ui.collapsing("Saved profile and switch behavior", |ui| {
        ui.small("Automatic restoration is disabled. Switching follows the observed pair. Local settings cannot confirm what the firmware restored.");
        match app.saved_review(&id,p,l) {
            Ok(review)=>{
                ui.label(format!("Profile {} · saved polling {} Hz across all layers. Layer lighting is saved locally. Base effects follow the hardware profile, with shared color storage and uncertain override recall.",p+1,review.polling));
                ui.label(format!("Layer {} · travel operations {} · latency {}. Latency uses shared storage. Travel requires the active pair even with an encoded address.",l+1,review.travel,review.latency.map_or_else(||"omitted".to_owned(),|ms|format!("{ms} ms"))));
                ui.label("Saved lighting");
                for setting in review.lighting {ui.label(setting);}
            }
            Err(reason)=>{ui.label(reason);}
        }
    });
    if !can_apply {
        return;
    }
    ui.strong("Last Apply on this connection");
    ui.small("A successful send confirms transmission only. Installed values have no independent readback here.");
    ui.label(
        app.last_apply
            .get(&id)
            .map_or("No completed result", String::as_str),
    );
}

fn requests(ui: &mut egui::Ui, scope: &PresetLighting) {
    use PresetLighting::*;
    let (raw, speed) = match scope {
        Off {} => return,
        PerKey { .. } => {
            ui.small("Only the override table changes. The existing base is unknown.");
            return;
        }
        Solid { color } => (color.brightness, None),
        Zones { keybed, side } => {
            if let Some(side) = side {
                ui.label(format!(
                    "Side request {}% CORE. No independent visible base change was observed.",
                    side.brightness
                ));
            }
            let Some(keybed) = keybed else {
                return;
            };
            (keybed.brightness, None)
        }
        StaticComposition {
            keybed,
            outer,
            outer_palette,
            outer_effect,
            outer_breathing_speed,
            keys,
        } => {
            ui.label(format!(
                "Generated keybed RGB scale {}% · {} custom overrides take precedence.",
                keybed.brightness,
                keys.len()
            ));
            (
                outer.brightness,
                outer_palette
                    .map(|p| p.speed)
                    .or(outer_effect.map(|e| e.speed))
                    .or(*outer_breathing_speed),
            )
        }
        GloriousMode { brightness, speed }
        | AcidMode { brightness, speed }
        | Rainbow { brightness, speed }
        | HeartbeatSensor { brightness, speed } => (*brightness, Some(*speed)),
        LinkedBreathing { color, speed }
        | Wave1 { color, speed }
        | Wave2 { color, speed }
        | SpiralingWave { color, speed }
        | Matrix2 { color, speed }
        | Matrix3 { color, speed }
        | FastRunWithoutTrace { color, speed }
        | DigitalTimes { color, speed }
        | Kamehemeha { color, speed }
        | Pingpong { color, speed }
        | RippleGraff { color, speed }
        | PassWithoutTrace { color, speed }
        | Surmount { color, speed } => (color.brightness, Some(*speed)),
    };
    if let Ok(level) = BaseBrightness::from_core(raw) {
        ui.label(format!("Stored request {raw}% CORE → {level}"));
    }
    if let Some(speed) = speed {
        ui.label(format!(
            "Requested speed {speed}% · 5% steps. Zero can still move."
        ));
    }
}

fn summary(op: &Op) -> String {
    use Op::*;
    match op {
        SetActuation {
            physical_key_id,
            actuation_mm,
            deadzone_mm,
            ..
        }
        | SetRapidTrigger {
            physical_key_id,
            actuation_mm,
            deadzone_mm,
            ..
        } => {
            let target = physical_key_id.map_or("All keys".into(), |id| format!("Key {id}"));
            let code =
                |value: Result<u8, _>| value.map_or_else(|_| "?".to_string(), |v| v.to_string());
            let rt = if let SetRapidTrigger {
                press_sensitivity_mm: p,
                release_sensitivity_mm: r,
                ..
            } = op
            {
                format!(
                    "Rapid Trigger press {p} mm → {}, release {r} mm → {}",
                    code(mm_to_rapid_trigger_fw(*p)),
                    code(mm_to_rapid_trigger_fw(*r))
                )
            } else {
                "Rapid Trigger off".into()
            };
            format!("{target} · actuation {actuation_mm} mm → code {} · deadzone {deadzone_mm} mm → code {} · {rt}",code(mm_to_actuation_fw(*actuation_mm)),code(mm_to_deadzone_fw(*deadzone_mm)))
        }
        SetPollingRate { profile, rate_hz } => format!(
            "Polling {rate_hz} Hz · preference for profile {} · shared firmware slot",
            profile + 1
        ),
        SetInputLatency { latency_ms } => {
            format!("Input latency label {latency_ms} ms · active context")
        }
        SetPerKeyLighting { keys } => format!(
            "Replace override table · {} entries, {} breathing",
            keys.len(),
            keys.iter().filter(|k| k.breathing).count()
        ),
        SetWaveLighting(e) => {
            let path = match e.wave() {
                glospace_core::presets::WaveEffect::Wave1 => "Repeating diagonal bands.",
                glospace_core::presets::WaveEffect::Wave2 => {
                    "A dark diagonal band crosses a lit background before restarting."
                }
            };
            format!("{e} {path}")
        }
        SetPatternLighting(e) => {
            use glospace_core::presets::PatternEffect::*;
            let observed = match e.effect() {
                Matrix3 => "Starts lit. Scattered keys dim and recover independently.",
                Matrix2 => "Scattered individual keys fade slowly on a dark background.",
                FastRunWithoutTrace => {
                    "A line moves out from the pressed key. Its shape is approximate."
                }
                Pingpong => "An upright band reverses at the sides. Both strips participate.",
                Kamehemeha => "Corner bundles rotate, contract and reopen into outward chevrons.",
                DigitalTimes => {
                    "Scattered fades. The archived fade step changes between 55 and 60%."
                }
                SpiralingWave => "Continuous mirrored wave. Travel speed is approximate.",
                Surmount => "Trigger and motion unresolved.",
            };
            let [r, g, b] = e.rgb();
            format!(
                "{} #{r:02X}{g:02X}{b:02X} · {} · effective speed {}% · {observed}",
                e.effect().label(),
                BaseBrightness::from_core(e.effective_brightness()).expect("validated level"),
                e.effective_speed()
            )
        }
        _ => op.description(),
    }
}
