// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
//! Compile-time alternative to the hardware worker. No runtime fallback.
use super::{GloSpaceApp, JobEffect, JobTask};
use crate::{
    backend::{CliCommand as Op, DeviceDescriptor},
    model::AppConfig,
};
use eframe::egui;
use glospace_core::presets::validate_device;
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct Simulation {
    pub(super) profiles: BTreeMap<(String, u8), Profile>,
}
#[derive(Clone, Default)]
pub(super) struct Profile {
    rate: Option<u32>,
    // Commands are snapshots of requested settings, never physical readback.
    base: Option<Op>,
    side: Option<Op>,
    overrides: Option<Op>,
    latency: BTreeMap<u8, u32>,
    travel: BTreeMap<(u8, Option<u8>), Op>,
}

impl Profile {
    fn record(&mut self, ops: Vec<Op>, pair: (u8, u8)) -> Result<(), String> {
        for op in ops {
            op.validate()?;
            match op {
                Op::SetProfile { profile, layer } if (profile, layer) == pair => {}
                Op::SetPollingRate { profile, rate_hz } if profile == pair.0 => {
                    self.rate = Some(rate_hz)
                }
                Op::SetInputLatency { latency_ms } => {
                    self.latency.insert(pair.1, latency_ms);
                }
                Op::SetActuation {
                    profile,
                    layer,
                    physical_key_id,
                    ..
                }
                | Op::SetRapidTrigger {
                    profile,
                    layer,
                    physical_key_id,
                    ..
                } if (profile, layer) == pair => {
                    if physical_key_id.is_none() {
                        self.travel.retain(|(l, _), _| *l != layer);
                    }
                    self.travel.insert((layer, physical_key_id), op);
                }
                Op::SetLighting { .. } => {
                    self.base = Some(op);
                    self.overrides = None;
                }
                Op::SetZoneLighting {
                    target: crate::model::LightingTarget::Side,
                    ..
                } => self.side = Some(op),
                Op::SetZoneLighting { .. }
                | Op::SetBuiltinLighting(_)
                | Op::SetReactiveLighting(_)
                | Op::SetPatternLighting(_)
                | Op::SetLinkedBreathing(_)
                | Op::SetWaveLighting(_) => self.base = Some(op),
                Op::SetPerKeyLighting { .. } => self.overrides = Some(op),
                _ => return Err("Unsupported operation or wrong pair".into()),
            }
        }
        Ok(())
    }
}

impl GloSpaceApp {
    fn fixture_devices(config: AppConfig, path: std::path::PathBuf) -> Self {
        let mut app = Self::from_config(config, path, String::new(), true);
        let ids: Vec<_> = app
            .config
            .devices
            .keys()
            .filter(|id| id.starts_with("342d:e3f0:"))
            .cloned()
            .collect();
        for (i, id) in ids.into_iter().enumerate() {
            let settings = app.config.device(&id).unwrap();
            let pair = (settings.selected_profile, settings.selected_layer);
            app.devices.push(DeviceDescriptor {
                id: id.clone(),
                path: format!("fixture://{}", i + 1),
                name: format!("Simulation {} · GMMK 3 PRO HE 75%", i + 1),
                vendor_id: 0x342d,
                product_id: 0xe3f0,
                device_type: "keyboard".into(),
                layout: "ISO".into(),
            });
            app.observe_hardware(&id, pair, false);
        }
        app
    }

    pub(super) fn start_job(
        &mut self,
        _: &egui::Context,
        _: impl Into<String>,
        effect: JobEffect,
        task: JobTask,
    ) {
        if self.is_busy() {
            return;
        }
        if matches!(task, JobTask::Discover) {
            self.notify(super::state::Scope::Page(self.page), "Fixture inventory");
            return;
        }
        match self.simulate(effect, task) {
            Ok(label) => {
                self.status.clear();
                self.notify(super::state::Scope::Page(self.page), label);
            }
            Err(e) => self.status = format!("Simulation · {e}"),
        }
    }

    fn simulate(&mut self, effect: JobEffect, task: JobTask) -> Result<String, String> {
        let target = self
            .selected_descriptor()
            .ok_or("Select a simulated device")?;
        if !target.path.starts_with("fixture://") {
            return Err("Expected a simulated device".into());
        }
        let (id, p, l) = self.editor_context().ok_or("Missing context")?;
        let pair = (p as u8, l as u8);
        let (label, ops) = match (effect, task) {
            (JobEffect::Tool, JobTask::Preset(d, preset, a, b))
                if &d == target && (a, b) == pair =>
            {
                preset.validate()?;
                validate_device(&preset, &d)?;
                let ops = glospace_core::planner::Planner::new(&self.config, &id, pair)?
                    .review(&preset)?
                    .into_manual()?;
                if !self.hardware_profiles.get(&id).is_some_and(|&(x, y)| {
                    glospace_core::presets::preset_target_matches(&ops, pair, (x as u8, y as u8))
                }) {
                    return Err("Inactive target".into());
                }
                (preset.name.clone(), ops)
            }
            _ => return Err("Inactive target or unavailable in fixture".into()),
        };
        if ops.is_empty() {
            return Err("No changes".into());
        }
        let key = (id.clone(), pair.0);
        let mut profile = self
            .simulation
            .profiles
            .get(&key)
            .cloned()
            .unwrap_or_default();
        profile.record(ops, pair)?;
        if let Some(hz) = profile.rate {
            self.sent_rates.insert((id.clone(), p), hz);
        }
        self.simulation.profiles.insert(key, profile);
        Ok(format!("Simulated · {label} · P{} / L{}", p + 1, l + 1))
    }
}

/// Inventory row for tests that only draw. The path cannot be opened.
pub(super) fn descriptor() -> DeviceDescriptor {
    DeviceDescriptor {
        id: "fixture".into(),
        path: "fixture://art".into(),
        name: "Glorious GMMK 3 PRO HE 75%".into(),
        vendor_id: 0x342d,
        product_id: 0xe3f0,
        device_type: "keyboard".into(),
        layout: "ISO".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::KeyboardLayout;
    use glospace_core::presets::{Color, Preset, PresetKind, PresetLighting};

    fn app() -> GloSpaceApp {
        let mut config = AppConfig::default();
        for suffix in ["first", "second"] {
            config.ensure_device(&format!("342d:e3f0:{suffix}"), KeyboardLayout::Iso);
        }
        let mut app = GloSpaceApp::fixture_devices(config, "/not-a-config".into());
        app.select_device(&egui::Context::default(), &app.devices[0].id.clone());
        app
    }
    fn lighting() -> Preset {
        let mut p = Preset::empty("Edited", KeyboardLayout::Iso);
        p.kind = PresetKind::Lighting;
        p.lighting = Some(PresetLighting::LinkedBreathing {
            color: Color {
                rgb: [45, 67, 89],
                brightness: 45,
            },
            speed: 75,
        });
        p
    }

    #[test]
    fn simulated_apply_is_a_single_explicit_click_bound_to_the_visible_target() {
        for transition in [false, true] {
            let mut app = app();
            let id = app.devices[0].id.clone();
            let initial = app.config.clone();
            let ctx = egui::Context::default();
            let mut pos = egui::Pos2::ZERO;
            let draft = lighting();
            for pressed in [None, Some(true), Some(false)] {
                if transition && pressed == Some(false) {
                    app.observe_hardware(&id, (1, 1), true);
                }
                let mut input = egui::RawInput::default();
                if let Some(pressed) = pressed {
                    input.events = vec![
                        egui::Event::PointerMoved(pos),
                        egui::Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers: Default::default(),
                        },
                    ];
                }
                let mut output = ctx.run_ui(input, |ui| {
                    app.displayed_apply(
                        ui,
                        &draft,
                        super::super::presets::ApplySource::Library("polling"),
                    );
                });
                if pressed.is_none() {
                    pos = output
                        .shapes
                        .iter()
                        .find_map(|s| {
                            if let egui::Shape::Text(t) = &s.shape {
                                (t.galley.text() == "Apply")
                                    .then_some(t.pos + t.galley.size() * 0.5)
                            } else {
                                None
                            }
                        })
                        .unwrap();
                }
                output.textures_delta.clear();
                if pressed != Some(false) {
                    assert!(app.simulation.profiles.is_empty());
                }
            }
            if transition || !glospace_core::MANUAL_CONFIGURATION {
                assert!(app.simulation.profiles.is_empty());
            } else {
                assert!(matches!(
                    app.simulation.profiles[&(id, 0)].base,
                    Some(Op::SetLinkedBreathing(_))
                ));
                assert!(app.notice.as_ref().unwrap().text.starts_with("Simulated"));
                assert_eq!(app.config, initial);
            }
            assert!(
                app.receiver.is_none()
                    && app.last_apply.is_empty()
                    && app.foreground_lock.is_none()
            );
        }
    }

    #[test]
    fn wrong_target_missing_observation_blocked_rate_and_experimental_effects_leave_no_state() {
        let mut app = app();
        let d = app.devices[0].clone();
        let mut blocked = Preset::empty("unsafe rate", KeyboardLayout::Iso);
        blocked.polling_rate_hz = Some(1000);
        let mut effect = lighting();
        effect.lighting = Some(PresetLighting::Surmount {
            color: Color {
                rgb: [1; 3],
                brightness: 45,
            },
            speed: 75,
        });
        for task in [
            JobTask::Preset(app.devices[1].clone(), lighting(), 0, 0),
            JobTask::Preset(d.clone(), lighting(), 0, 1),
            JobTask::Preset(d.clone(), blocked, 0, 0),
            JobTask::Preset(d.clone(), effect, 0, 0),
            JobTask::Commands(d.clone(), vec![Op::Reset]),
            JobTask::DownloadFirmware(d.clone()),
        ] {
            assert!(app.simulate(JobEffect::Tool, task).is_err());
        }
        app.hardware_profiles.clear();
        assert!(app
            .simulate(JobEffect::Tool, JobTask::Preset(d, lighting(), 0, 0))
            .is_err());
        assert!(app.simulation.profiles.is_empty());
    }

    #[test]
    fn profile_scoped_values_survive_layer_changes_and_devices_are_isolated() {
        let mut app = app();
        let d = app.devices[0].clone();
        app.simulate(
            JobEffect::Tool,
            JobTask::Preset(d.clone(), lighting(), 0, 0),
        )
        .unwrap();
        for layer in [0, 2] {
            app.observe_hardware(&d.id, (0, layer), true);
            let mut preset = Preset::empty("Timing", KeyboardLayout::Iso);
            preset.input_latency_ms = Some(if layer == 0 { 8 } else { 16 });
            preset.polling_rate_hz = Some(4000);
            app.simulate(
                JobEffect::Tool,
                JobTask::Preset(d.clone(), preset, 0, layer as u8),
            )
            .unwrap();
        }
        let profile = &app.simulation.profiles[&(d.id, 0)];
        assert_eq!(profile.rate, Some(4000));
        assert_eq!(profile.latency, BTreeMap::from([(0, 8), (2, 16)]));
        assert!(profile.base.is_some());
        assert_eq!(app.simulation.profiles.len(), 1);
        assert!(app.last_apply.is_empty());
    }
}
