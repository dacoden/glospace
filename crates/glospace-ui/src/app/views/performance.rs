// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
use crate::keyboard::surface::{Board, Keys, DARK};
use crate::model::{DeviceSettings, KeyPerformanceSettings as Settings, KeyboardLayout};
use eframe::egui::{self, Color32, Ui};
use glospace_core::presets::{Performance, PerformanceScope, Preset};
use std::collections::BTreeMap;

#[derive(Default)]
struct Edit {
    actuation: Option<f32>,
    deadzone: Option<f32>,
    enabled: Option<bool>,
    press: Option<f32>,
    release: Option<f32>,
}
impl Edit {
    fn apply(&self, k: &mut Settings) {
        if let Some(v) = self.actuation {
            k.actuation_mm = v;
        }
        if let Some(v) = self.deadzone {
            k.deadzone_mm = v;
        }
        let rt = &mut k.rapid_trigger;
        if let Some(v) = self.enabled {
            rt.enabled = v;
        }
        if let Some(v) = self.press {
            rt.press_sensitivity_mm = v;
        }
        if let Some(v) = self.release {
            rt.release_sensitivity_mm = v;
        }
    }
    fn changed(&self) -> bool {
        self.actuation.is_some()
            || self.deadzone.is_some()
            || self.enabled.is_some()
            || self.press.is_some()
            || self.release.is_some()
    }
}

fn changes(ui: &mut Ui, values: &[&Settings]) -> Edit {
    let first = values[0];
    let slider = |ui: &mut Ui, label: &str, max: f32, read: fn(&Settings) -> f32| {
        let mut v = read(first);
        let mixed = values.iter().any(|k| read(k) != v);
        ui.label(if mixed {
            format!("{label} · mixed")
        } else {
            label.into()
        });
        crate::app::theme::slider(
            ui,
            egui::Slider::new(&mut v, 0.1..=max)
                .step_by(0.1)
                .suffix(" mm"),
        )
        .changed()
        .then_some(v)
    };
    let mut edit = Edit::default();
    let mut enabled = first.rapid_trigger.enabled;
    let mixed = values.iter().any(|k| k.rapid_trigger.enabled != enabled);
    if ui
        .add(
            egui::Checkbox::new(
                &mut enabled,
                if mixed {
                    "Rapid Trigger · mixed"
                } else {
                    "Rapid Trigger"
                },
            )
            .indeterminate(mixed),
        )
        .changed()
    {
        edit.enabled = Some(enabled);
    }
    ui.columns(
        if ui.available_width() > 660. && enabled && !mixed {
            4
        } else {
            2
        },
        |cols| {
            edit.actuation = slider(&mut cols[0], "Actuation", 3.7, |k| k.actuation_mm);
            edit.deadzone = slider(&mut cols[1], "Deadzone", 3.7, |k| k.deadzone_mm);
            if enabled && (!mixed || edit.enabled.is_some()) {
                let offset = cols.len() - 2;
                edit.press = slider(&mut cols[offset], "RT press", 1., |k| {
                    k.rapid_trigger.press_sensitivity_mm
                });
                edit.release = slider(&mut cols[offset + 1], "RT release", 1., |k| {
                    k.rapid_trigger.release_sensitivity_mm
                });
            }
        },
    );
    edit
}

// A category absent from a partial preset stays absent until a property is edited.
// A contextual command also lets a full draft leave an entire category alone.
fn omit(ui: &mut Ui, label: &str, included: bool) -> bool {
    let mut remove = false;
    let response = ui.strong(label);
    if included {
        response
            .on_hover_text("Right-click to leave unchanged")
            .context_menu(|ui| {
                if ui.button("Leave unchanged").clicked() {
                    remove = true;
                    ui.close();
                }
            });
    } else {
        response.on_hover_text("Unchanged until edited");
    }
    remove
}

fn tune(
    ui: &mut Ui,
    layout: KeyboardLayout,
    global: &mut Settings,
    table: &mut BTreeMap<String, Settings>,
    selection: &mut Keys,
    per_key: &mut bool,
    travel: &mut Option<PerformanceScope>,
) {
    let mut changed = false;
    let mut board = Board::new(ui, layout);
    board.interact(ui, selection, false);
    board.paint(ui, selection, None, |key, _| {
        if key.logical_id == "Badge" {
            return (DARK, false);
        }
        let value = if *per_key {
            table.get(key.logical_id)
        } else {
            Some(&*global)
        };
        let Some(k) = value else { return (DARK, false) };
        let amount = (140. - k.actuation_mm * 26.) as u8;
        (
            if k.rapid_trigger.enabled {
                Color32::from_rgb(35, amount + 60, 154)
            } else {
                Color32::from_rgb(53, amount, 185)
            },
            k.rapid_trigger.enabled,
        )
    });
    board.toolbar(ui, selection);
    if selection.is_empty() {
        ui.horizontal_wrapped(|ui| {
            if omit(ui, "Actuation", travel.is_some()) {
                *travel = None;
            }
            changed |= crate::app::theme::choice(ui, per_key, false, "All keys").changed();
            changed |= crate::app::theme::choice(ui, per_key, true, "Per key").changed();
            if *per_key {
                ui.label(format!(
                    "{} assigned   ·   {} Rapid Trigger",
                    table.len(),
                    table.values().filter(|x| x.rapid_trigger.enabled).count()
                ));
                if !table.is_empty() && ui.button("Clear overrides").clicked() {
                    changed = true;
                    table.clear();
                }
            }
        });
        if !*per_key {
            let edit = changes(ui, &[global]);
            changed |= edit.changed();
            edit.apply(global);
        }
    } else {
        ui.horizontal_wrapped(|ui| {
            ui.strong(format!("Selected keys · {}", selection.len()));
            if selection.iter().any(|key| table.contains_key(key))
                && ui.button("Remove overrides").clicked()
            {
                changed |= *per_key;
                table.retain(|name, _| !selection.contains(name));
            }
        });
        let values: Vec<_> = selection
            .iter()
            .map(|name| table.get(name).unwrap_or(global))
            .collect();
        let edit = changes(ui, &values);
        if edit.changed() {
            for name in selection.iter() {
                edit.apply(table.entry(name.clone()).or_insert_with(|| global.clone()));
            }
            changed = true;
            board.remember(ui, selection);
            *per_key = true;
        }
    }
    if changed {
        *travel = Some(scope(*per_key, table, global));
    }
}

#[derive(Clone, Default)]
struct Travel {
    all: Settings,
    keys: BTreeMap<String, Settings>,
    selection: Keys,
    per_key: bool,
}

impl Travel {
    fn new(device: Option<&DeviceSettings>) -> Self {
        let Some(d) = device else {
            return Self::default();
        };
        Self {
            all: d.layer().global_settings(),
            keys: d.layer().per_key.clone(),

            per_key: d.layer().target_mode == crate::model::KeyTargetMode::PerKey,
            ..Self::default()
        }
    }
    fn sync(&mut self, scope: &PerformanceScope) {
        match scope {
            PerformanceScope::All { settings } => {
                self.all = settings.key_settings(std::mem::take(&mut self.all));
                self.per_key = false;
            }
            PerformanceScope::PerKey { keys } => {
                self.keys.retain(|name, _| keys.contains_key(name));
                for (id, k) in keys {
                    let v = self.keys.entry(id.clone()).or_default();
                    *v = k.key_settings(std::mem::take(v));
                }
                self.per_key = true;
            }
        }
    }
}

fn scope(per_key: bool, keys: &BTreeMap<String, Settings>, all: &Settings) -> PerformanceScope {
    if per_key {
        PerformanceScope::PerKey {
            keys: keys
                .iter()
                .map(|(k, v)| (k.clone(), Performance::from(v)))
                .collect(),
        }
    } else {
        PerformanceScope::All {
            settings: Performance::from(all),
        }
    }
}

// A partial preset can display the profile rate without capturing it. Preserve
// a named preset's own rate and allow an explicit return to an earlier sent value.
#[derive(Clone, Copy, Default)]
pub(in crate::app) struct Rate {
    pub saved: Option<u32>,
    pub sent: Option<u32>,
    pub named_value: bool,
}
impl Rate {
    fn edit(self, rate: u32) -> Option<u32> {
        (self.named_value || self.saved != Some(rate) || self.sent.is_some_and(|last| last != rate))
            .then_some(rate)
    }
}

pub(in crate::app) fn preset(
    ui: &mut Ui,
    draft: &mut Preset,
    device: Option<&DeviceSettings>,
    rate_context: Rate,
) {
    let id = ui.make_persistent_id(("travel", draft.layout.label()));
    let mut state = ui
        .data_mut(|d| d.remove_temp::<Travel>(id))
        .unwrap_or_else(|| Travel::new(device));
    if let Some(scope) = &draft.performance {
        state.sync(scope);
    }
    tune(
        ui,
        draft.layout,
        &mut state.all,
        &mut state.keys,
        &mut state.selection,
        &mut state.per_key,
        &mut draft.performance,
    );
    if state.selection.is_empty() {
        let latency = |ui: &mut Ui| {
            ui.horizontal_wrapped(|ui| {
                if omit(ui, "Input latency", draft.input_latency_ms.is_some()) {
                    draft.input_latency_ms = None;
                }
                for ms in [0, 2, 8, 16] {
                    crate::app::theme::choice(
                        ui,
                        &mut draft.input_latency_ms,
                        Some(ms),
                        format!("{ms} ms"),
                    );
                }
            });
        };
        let polling = |ui: &mut Ui| {
            ui.horizontal_wrapped(|ui| {
                if omit(ui, "Polling rate", draft.polling_rate_hz.is_some()) {
                    draft.polling_rate_hz = None;
                }
                let current = draft.polling_rate_hz.or(rate_context.saved);
                #[cfg(test)]
                ui.data_mut(|d| d.insert_temp(egui::Id::new("shown-rate"), current));
                for rate in [2000, 4000, 8000] {
                    if crate::app::theme::option(ui, current == Some(rate), format!("{rate} Hz"))
                        .clicked()
                    {
                        // An explicit click can send a saved preference after restart.
                        // Merely opening a profile or returning a draft to its
                        // baseline never opts the user into a rate change.
                        draft.polling_rate_hz = if device.is_some()
                            && draft.polling_rate_hz.is_none()
                            && rate_context.sent != Some(rate)
                        {
                            Some(rate)
                        } else {
                            rate_context.edit(rate)
                        };
                    }
                }
            });
        };
        ui.separator();
        super::paired(ui, latency, polling);
    }
    ui.data_mut(|d| d.insert_temp(id, state));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reverting_a_rate_after_apply_remains_an_explicit_change() {
        let mut choices = Rate {
            saved: Some(8000),
            ..Default::default()
        };
        assert_eq!(choices.edit(8000), None);
        assert_eq!(choices.edit(4000), Some(4000));
        choices.sent = Some(4000);
        assert_eq!(choices.edit(8000), Some(8000));
        choices.sent = Some(8000);
        assert_eq!(choices.edit(8000), None);
        choices.named_value = true;
        assert_eq!(choices.edit(8000), Some(8000));
    }
    #[test]
    fn one_edit_keeps_other_fields_mixed() {
        let mut a = Settings::default();
        let mut b = Settings {
            actuation_mm: 2.5,
            ..Default::default()
        };
        b.rapid_trigger.enabled = true;
        b.rapid_trigger.release_sensitivity_mm = 0.6;
        let edit = Edit {
            deadzone: Some(2.),
            ..Default::default()
        };
        edit.apply(&mut a);
        edit.apply(&mut b);
        assert_eq!(a.deadzone_mm, b.deadzone_mm);
        assert_eq!(b.actuation_mm, 2.5);
        assert_eq!(b.rapid_trigger.release_sensitivity_mm, 0.6);
        assert_ne!(a.rapid_trigger, b.rapid_trigger);
    }
}
