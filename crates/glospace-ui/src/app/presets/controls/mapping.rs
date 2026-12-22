// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
//! Local key assignments. This editor deliberately owns no hardware state.
mod advanced;
use super::Preset;
use crate::keyboard::{
    rows,
    surface::{Board, Keys, DARK},
};
use eframe::egui::{self, Color32};
use glospace_core::macros::{Library, Mode};
use glospace_core::mapping::{Action, Modifier};

#[derive(Default, Clone)]
struct Picker {
    search: String,
    category: Option<&'static str>,
    modifier: Option<Modifier>,
    second: Option<Modifier>,
    mode: Mode,
}

fn assign(preset: &mut Preset, keys: &Keys, action: Option<Action>) -> bool {
    if keys.is_empty()
        || keys.iter().any(|id| {
            glospace_core::mapping::source(preset.layout, id).is_none()
                || action.is_some_and(|a| a.plan_for(preset.layout, id).is_err())
                || matches!(preset.bindings.get(id), Some(Action::Opaque { .. }))
        })
    {
        return false;
    }
    for id in keys {
        if let Some(value) = action {
            preset.bindings.insert(id.clone(), value);
        } else {
            preset.bindings.remove(id);
        }
    }
    true
}

fn picker(ui: &mut egui::Ui, state: &mut Picker, macros: &Library) -> Option<Action> {
    if macros.is_empty() && state.category == Some("Macros") {
        state.category = None;
    }
    let mut choice = None;
    ui.horizontal_wrapped(|ui| {
        ui.add(
            egui::TextEdit::singleline(&mut state.search)
                .desired_width(145.)
                .hint_text("Find an action"),
        );
        egui::ComboBox::from_id_salt("category")
            .selected_text(state.category.unwrap_or("All actions"))
            .show_ui(ui, |ui| {
                crate::app::theme::choice(ui, &mut state.category, None, "All actions");
                if !macros.is_empty() {
                    crate::app::theme::choice(ui, &mut state.category, Some("Macros"), "Macros");
                }
                let mut last = "";
                for (_, group, _) in Action::choices() {
                    if group != last {
                        crate::app::theme::choice(ui, &mut state.category, Some(group), group);
                        last = group;
                    }
                }
            });
        if state.category == Some("Macros") {
            for mode in Mode::ALL {
                crate::app::theme::choice(ui, &mut state.mode, mode, mode.label());
            }
            return;
        }
        egui::ComboBox::from_id_salt("modifier")
            .selected_text(state.modifier.map_or("No modifier", Modifier::label))
            .show_ui(ui, |ui| {
                crate::app::theme::choice(ui, &mut state.modifier, None, "No modifier");
                for m in Modifier::ALL {
                    crate::app::theme::choice(ui, &mut state.modifier, Some(m), m.label());
                }
            });
        if let Some(first) = state.modifier {
            if state.second == Some(first) {
                state.second = None;
            }
            egui::ComboBox::from_id_salt("second-modifier")
                .selected_text(state.second.map_or("Add modifier", Modifier::label))
                .show_ui(ui, |ui| {
                    crate::app::theme::choice(ui, &mut state.second, None, "No second modifier");
                    for m in Modifier::ALL {
                        if m != first {
                            crate::app::theme::choice(ui, &mut state.second, Some(m), m.label());
                        }
                    }
                });
        } else {
            state.second = None;
        }
    });
    let search = state.search.trim().to_lowercase();
    let mut any = false;
    if !macros.is_empty() && state.category.is_none_or(|g| g == "Macros") {
        ui.horizontal_wrapped(|ui| {
            if state.category.is_none() {
                if ui.small_button("Macros…").clicked() {
                    state.category = Some("Macros");
                }
                return;
            }
            for (&id, seq) in macros {
                if seq.name.to_lowercase().contains(&search) {
                    any = true;
                    if ui
                        .push_id(id.to_string(), |ui| {
                            ui.button(&seq.name)
                                .on_hover_text(format!("{} events · {id}", seq.events.len()))
                                .clicked()
                        })
                        .inner
                    {
                        choice = Some(Action::Macro {
                            id,
                            mode: state.mode,
                        });
                    }
                }
            }
        });
    }
    ui.horizontal_wrapped(|ui| {
        for (mut action, group, label) in Action::choices() {
            if state.category.is_some_and(|g| g != group)
                || (!search.is_empty() && !label.to_ascii_lowercase().contains(&search))
            {
                continue;
            }
            if let Some(m) = state.modifier {
                let Action::Keyboard {
                    usage: usage @ 4..=100,
                    ..
                } = action
                else {
                    continue;
                };
                action = match state.second {
                    Some(second) => Action::Chord {
                        first: m,
                        second,
                        usage,
                    },
                    None => Action::Keyboard {
                        usage,
                        modifier: Some(m),
                    },
                };
            }
            any = true;
            if ui
                .button(label)
                .on_hover_ui(|ui| {
                    ui.label(format!("Assign {}", action.label()));
                })
                .clicked()
            {
                choice = Some(action);
            }
        }
    });
    if !any {
        ui.small("No matches. Check the filter and modifier.");
    }
    choice
}

pub(super) fn editor(ui: &mut egui::Ui, preset: &mut Preset, macros: &Library) {
    ui.push_id(("mapping", preset.layout.label()), |ui| {
        let id = ui.id();
        let mut keys = ui
            .data_mut(|d| d.remove_temp::<Keys>(id))
            .unwrap_or_default();
        let mut board = Board::new(ui, preset.layout);
        board.interact(ui, &mut keys, false);
        keys.remove("Fn");
        board.paint(ui, &keys, None, |key, _| {
            match preset.bindings.get(key.logical_id) {
                Some(Action::Opaque { .. }) => (Color32::from_rgb(112, 82, 52), true),
                Some(Action::Dks { .. }) => (Color32::from_rgb(146, 72, 48), true),
                Some(Action::ModTap { .. }) => (Color32::from_rgb(46, 85, 155), true),
                Some(Action::Toggle { .. }) => (Color32::from_rgb(126, 67, 117), true),
                Some(_) => (Color32::from_rgb(24, 111, 113), true),
                None => (DARK, false),
            }
        });
        board.toolbar(ui, &mut keys);
        keys.remove("Fn");
        ui.horizontal_wrapped(|ui| {
            ui.strong(format!("{} bindings", preset.bindings.len()));
            for key in rows(preset.layout).iter().flat_map(|row| row.iter()) {
                if let Some(value) = preset.bindings.get(key.logical_id) {
                    if ui
                        .small_button(format!(
                            "{} → {}",
                            key.label,
                            match *value {
                                Action::Macro { id, mode } => format!(
                                    "{} · {}",
                                    macros.get(&id).map_or("Missing macro", |s| s.name.as_str()),
                                    mode.label()
                                ),
                                _ => value.label(),
                            }
                        ))
                        .clicked()
                    {
                        keys.clear();
                        keys.insert(key.logical_id.to_owned());
                    }
                }
            }
        });
        if !keys.is_empty() {
            ui.separator();
            let locked = keys
                .iter()
                .any(|k| matches!(preset.bindings.get(k), Some(Action::Opaque { .. })));
            ui.horizontal_wrapped(|ui| {
                let title = if keys.len() == 1 {
                    let key = keys.first().unwrap();
                    rows(preset.layout)
                        .iter()
                        .flat_map(|r| r.iter())
                        .find(|def| def.logical_id == key)
                        .map_or_else(|| key.clone(), |k| k.label.to_owned())
                } else {
                    format!("{} keys", keys.len())
                };
                ui.strong(format!("Assign to {title}"));
                if !locked
                    && keys.iter().any(|k| preset.bindings.contains_key(k))
                    && ui
                        .button("Remove binding")
                        .on_hover_text("Remove from this draft only")
                        .clicked()
                {
                    assign(preset, &keys, None);
                }
            });
            if locked {
                ui.label("Unrecognized assignment preserved. Select other keys to edit.");
            } else {
                let mut filters = ui
                    .data_mut(|d| d.remove_temp::<Picker>(id))
                    .unwrap_or_default();
                let choice = if preset.layout == glospace_core::model::KeyboardLayout::Iso {
                    advanced::picker(ui, preset, &keys, &mut filters, macros)
                } else {
                    picker(ui, &mut filters, macros)
                };
                if let Some(action) = choice {
                    if assign(preset, &keys, Some(action)) {
                        board.remember(ui, &keys);
                    }
                }
                ui.data_mut(|d| d.insert_temp(id, filters));
            }
        } else if preset.bindings.is_empty() {
            ui.small("Select keys to create a local binding. Fn is reserved.");
        }
        ui.data_mut(|d| d.insert_temp(id, keys));
    });
}

#[test]
fn multi_assignment_is_all_or_nothing_for_reserved_and_unknown_sources() {
    use glospace_core::{model::KeyboardLayout, presets::PresetKind};
    let mut preset = Preset::empty("Nav", KeyboardLayout::Iso);
    preset.kind = PresetKind::Mapping;
    let mut keys = Keys::from(["KeyQ".into(), "KeyW".into()]);
    let action = Action::decode([0, 224, 4, 0]);
    assert!(assign(&mut preset, &keys, Some(action)));
    assert_eq!(preset.bindings.len(), 2);
    preset.bindings.insert(
        "KeyA".into(),
        Action::Opaque {
            bytes: [9, 0, 1, 0],
        },
    );
    let before = preset.clone();
    for protected in ["Fn", "Badge", "KeyA"] {
        keys.insert(protected.into());
        assert!(!assign(&mut preset, &keys, None));
        assert_eq!(before, preset);
        keys.remove(protected);
    }
    assert!(assign(&mut preset, &keys, None));
    assert_eq!(preset.bindings.len(), 1);
}

#[test]
fn advanced_group_edits_preserve_unselected_and_reject_ambiguous_toggle_sources() {
    use glospace_core::{
        mapping::advanced::ToggleStyle, model::KeyboardLayout, presets::PresetKind,
    };
    let mut p = Preset::empty("Layer", KeyboardLayout::Iso);
    p.kind = PresetKind::Mapping;
    let original = Action::decode([0, 224, 6, 0]);
    p.bindings.insert("KeyC".into(), original);
    let mut keys = Keys::from(["KeyQ".into(), "KeyW".into()]);
    let a = Action::ModTap {
        tap: 5,
        hold: 225,
        timeout_ms: 222,
    };
    assert!(assign(&mut p, &keys, Some(a)));
    assert_eq!(p.bindings["KeyQ"], a);
    assert_eq!(p.bindings["KeyW"], a);
    assert_eq!(p.bindings["KeyC"], original);
    let toggle = Action::Toggle {
        usage: 8,
        style: ToggleStyle::Hold,
    };
    keys.insert("Hashtag".into());
    let before = p.clone();
    assert!(!assign(&mut p, &keys, Some(toggle)));
    assert_eq!(p, before);
    keys.remove("Hashtag");
    assert!(assign(&mut p, &keys, Some(toggle)));
    assert_eq!(p.bindings["KeyC"], original);
    assert!(p.validate().is_ok());
    let dks = Action::Dks {
        threshold_hundredths: 150,
        stages: [
            Some(glospace_core::mapping::advanced::Stroke {
                usage: 10,
                continuous: false,
            }),
            None,
            None,
            None,
        ],
    };
    assert!(assign(&mut p, &keys, Some(dks)));
    assert_eq!(p.bindings["KeyQ"], dks);
    assert_eq!(p.bindings["KeyW"], dks);
    assert_eq!(p.bindings["KeyC"], original);
    assert!(p.validate().is_ok());
}
