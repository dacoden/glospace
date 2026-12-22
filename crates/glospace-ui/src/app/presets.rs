// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
//! Presentation only; validation, library mutations and plans live in core.
mod apply;
mod controls;
mod debug;
mod drafts;
#[cfg(test)]
mod feedback_tests;
pub(super) mod icons;
#[cfg(test)]
mod tests;
mod toolbar;
pub(super) use toolbar::feedback;

use super::{GloSpaceApp, JobEffect, JobTask};
use eframe::egui;
use glospace_core::{
    model::KeyboardLayout,
    presets::{performance_templates, Preset, PresetKind, PresetLighting},
};
use std::{collections::BTreeMap, path::Path};

#[derive(Debug, Hash, PartialEq, Eq)]
pub(super) enum ApplySource<'a> {
    Profile(bool),
    Library(&'a str),
}

#[derive(Default)]
pub(super) struct Editor {
    kind: PresetKind,
    template: String,
    selected: String,
    sources: BTreeMap<String, String>,
    drafts: BTreeMap<String, Preset>,
    profiles: BTreeMap<super::synchronization::EditorContext, Preset>,
    rates: BTreeMap<(String, usize), u32>,
    new_id: String,
    new_name: String,
    file: String,
    library_open: bool,
    draft_epoch: u64,
}

impl GloSpaceApp {
    pub(super) fn cancel_consent(&mut self) {
        self.confirm_reset = false;
    }
    pub(super) fn draft_references(&self, id: glospace_core::macros::MacroId) -> bool {
        let e = &self.mapping_editor;
        e.profiles
            .values()
            .chain(e.drafts.values())
            .any(|p| glospace_core::macros::references(&p.bindings, id) > 0)
    }
    pub(super) fn editor_page(&mut self, ui: &mut egui::Ui, kind: PresetKind, height: f32) {
        let mut editor = match kind {
            PresetKind::Performance => std::mem::take(&mut self.preset_editor),
            PresetKind::Mapping => std::mem::take(&mut self.mapping_editor),
            PresetKind::Lighting => std::mem::take(&mut self.lighting_preset_editor),
        };
        editor.kind = kind;
        let context = self.editor_context();
        ui.push_id((kind.label(), context), |ui| editor.ui(self, ui, height));
        match kind {
            PresetKind::Performance => self.preset_editor = editor,
            PresetKind::Mapping => self.mapping_editor = editor,
            PresetKind::Lighting => self.lighting_preset_editor = editor,
        }
    }
    /// Put known library entries on screen without a click or a save.
    #[cfg(test)]
    pub(super) fn open_for_snapshot(&mut self, edited: bool) {
        self.preset_editor.selected = "fps".into();
        self.lighting_preset_editor.selected = "spectrum".into();
        if edited {
            let mut draft = self.config.presets["spectrum"].clone();
            draft.lighting = Some(PresetLighting::Rainbow {
                brightness: 85,
                speed: 60,
            });
            self.lighting_preset_editor
                .drafts
                .insert("spectrum".into(), draft);
        }
    }
    #[cfg(test)]
    pub(super) fn presets_ui(&mut self, ui: &mut egui::Ui, kind: PresetKind) {
        self.editor_page(ui, kind, ui.available_height());
    }
    #[cfg(test)]
    pub(super) fn lighting_ui(&mut self, ui: &mut egui::Ui) {
        self.presets_ui(ui, PresetKind::Lighting);
    }
    #[cfg(test)]
    pub(super) fn performance_ui(&mut self, ui: &mut egui::Ui) {
        self.presets_ui(ui, PresetKind::Performance);
    }
}

impl Editor {
    fn mutation(&mut self, app: &mut GloSpaceApp, result: Result<(), String>) {
        match result {
            Ok(()) => {
                app.record_change();
                app.save_config(Some(self.scope(app)));
            }
            Err(error) => app.report(self.scope(app), error),
        }
    }

    fn ui(&mut self, app: &mut GloSpaceApp, ui: &mut egui::Ui, height: f32) {
        ui.data_mut(|d| d.remove::<bool>(egui::Id::new("incomplete-color")));
        let start = ui.next_widget_position().y;
        self.toolbar(app, ui);
        ui.separator();
        let viewport = (height - (ui.next_widget_position().y - start) - 67.).max(40.);
        let body = egui::ScrollArea::vertical()
            .id_salt("editor-body")
            .max_height(viewport)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                if self.library_open {
                    ui.group(|ui| self.library(app, ui));
                }
                let mut draft = match self.current(app) {
                    Ok(p) => p,
                    Err(reason) => {
                        ui.label(reason);
                        return None;
                    }
                };
                let before = draft.clone();
                let profile_device = app
                    .selected_device_id
                    .as_ref()
                    .and_then(|id| app.config.device(id));
                let device = if self.selected.is_empty() {
                    profile_device
                } else {
                    None
                };
                ui.push_id((&self.selected, self.draft_epoch), |ui| {
                    let rate = crate::app::views::performance::Rate {
                        saved: profile_device.map(|d| d.profile().polling_rate_hz),
                        sent: if self.kind == PresetKind::Performance {
                            app.editor_context()
                                .and_then(|(id, p, _)| app.sent_rates.get(&(id, p)).copied())
                        } else {
                            None
                        },
                        named_value: app
                            .config
                            .presets
                            .get(&self.selected)
                            .is_some_and(|saved| saved.polling_rate_hz.is_some()),
                    };
                    let measure = ui.make_persistent_id("content-height");
                    let last = ui.data(|d| d.get_temp::<f32>(measure)).unwrap_or(viewport);
                    let pad = |h: f32| {
                        if self.library_open {
                            0.
                        } else {
                            ((viewport - h) * 0.46).max(0.)
                        }
                    };
                    ui.add_space(pad(last));
                    let width = crate::keyboard::surface::Board::width(ui);
                    // Reserve space for both color columns without shrinking keycaps
                    // indefinitely on short, tiled monitors.
                    let reserve = match draft.lighting {
                        Some(PresetLighting::StaticComposition { .. }) => 248.,
                        Some(_) => 178.,
                        None => 207.,
                    };
                    let width = width.min(((viewport - reserve) * 17.2 / 7.3).max(620.));
                    let left = (ui.available_width() - width).max(0.) * 0.5;
                    let content = ui
                        .horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing.x = 0.;
                            ui.add_space(left);
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.x = 9.;
                                ui.set_width(width);
                                controls::editor(ui, &mut draft, device, rate, &app.config.macros);
                            });
                        })
                        .response
                        .rect;
                    if (pad(last) - pad(content.height())).abs() > 0.5 {
                        ui.ctx().request_repaint();
                    }
                    ui.data_mut(|d| d.insert_temp(measure, content.height()));
                    #[cfg(test)]
                    ui.data_mut(|d| {
                        d.insert_temp(egui::Id::new("editor-fit"), (content, ui.clip_rect()))
                    });
                });
                let changed = before != draft;
                if changed {
                    app.revision = app.revision.wrapping_add(1);
                    ui.ctx().request_repaint();
                }
                if changed
                    || (!self.selected.is_empty() && !self.drafts.contains_key(&self.selected))
                {
                    self.stage(app, draft.clone());
                }
                Some(draft)
            })
            .inner;
        if let Some(draft) = body {
            let source = if self.selected.is_empty() {
                ApplySource::Profile(self.profile_dirty(app))
            } else {
                ApplySource::Library(&self.selected)
            };
            if app.displayed_apply(ui, &draft, source) {
                self.save(app, draft);
            }
        }
    }

    fn library(&mut self, app: &mut GloSpaceApp, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.label("New ID");
            ui.text_edit_singleline(&mut self.new_id);
            ui.label("Name");
            ui.text_edit_singleline(&mut self.new_name);
        });
        if self.kind == PresetKind::Performance {
            let templates = performance_templates();
            if !templates.contains_key(&self.template) {
                self.template = "fps".into();
            }
            ui.horizontal_wrapped(|ui| {
                egui::ComboBox::from_id_salt("builtin-template")
                    .selected_text(&templates[&self.template].name)
                    .show_ui(ui, |ui| {
                        for (id, template) in &templates {
                            crate::app::theme::choice(
                                ui,
                                &mut self.template,
                                id.clone(),
                                &template.name,
                            );
                        }
                    });
                if ui.button("Create from template").clicked() {
                    let mut preset = templates[&self.template].clone();
                    if !self.new_name.trim().is_empty() {
                        preset.name = self.new_name.clone();
                    }
                    let result = app.config.insert_preset(&self.new_id, preset);
                    if result.is_ok() {
                        self.selected = self.new_id.clone();
                    }
                    self.mutation(app, result);
                }
                if ui
                    .add_enabled(
                        app.config.presets.contains_key(&self.selected),
                        egui::Button::new("Restore template into draft"),
                    )
                    .clicked()
                {
                    let mut restored = templates[&self.template].clone();
                    let current = &app.config.presets[&self.selected];
                    restored.name = current.name.clone();
                    restored.layout = current.layout;
                    self.draft_epoch = self.draft_epoch.wrapping_add(1);
                    self.drafts.insert(self.selected.clone(), restored);
                }
            });
        }
        ui.horizontal_wrapped(|ui| {
            if ui.button("Create empty").clicked() {
                let mut empty = Preset::empty(&self.new_name, KeyboardLayout::Iso);
                empty.kind = self.kind;
                let result = app.config.insert_preset(&self.new_id, empty);
                if result.is_ok() {
                    self.selected = self.new_id.clone();
                }
                self.mutation(app, result);
            }
            if ui.button("Save draft as new preset").clicked() {
                let result = self.current(app).and_then(|mut preset| {
                    preset.name = self.new_name.clone();
                    app.config.insert_preset(&self.new_id, preset)
                });
                if result.is_ok() {
                    self.selected = self.new_id.clone();
                }
                self.mutation(app, result);
            }
            if ui
                .add_enabled(
                    app.config.presets.contains_key(&self.selected),
                    egui::Button::new("Duplicate saved preset"),
                )
                .clicked()
            {
                let result =
                    app.config
                        .duplicate_preset(&self.selected, &self.new_id, &self.new_name);
                if result.is_ok() {
                    self.selected = self.new_id.clone();
                }
                self.mutation(app, result);
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.label("Import/export file path");
            ui.text_edit_singleline(&mut self.file);
            if ui.button("Import as new ID").clicked() {
                let result = glospace_core::presets::read_import(Path::new(&self.file)).and_then(
                    |presets| {
                        if !presets.iter().any(|p| p.kind == self.kind) {
                            return Err("Import this preset from its corresponding tab".into());
                        }
                        app.config.import_presets(&self.new_id, presets)
                    },
                );
                if let Ok(ids) = &result {
                    self.selected = ids
                        .iter()
                        .find(|id| app.config.presets[*id].kind == self.kind)
                        .unwrap()
                        .clone();
                }
                self.mutation(app, result.map(|_| ()));
            }
            if ui.button("Export saved preset").clicked() {
                let result = app
                    .config
                    .presets
                    .get(&self.selected)
                    .ok_or_else(|| "Choose a preset".into())
                    .and_then(|p| p.export(Path::new(&self.file)))
                    .map(|_| "Exported to a new file".to_owned());
                let scope = self.scope(app);
                match result {
                    Ok(text) => app.notify(scope, text),
                    Err(error) => app.report(scope, error),
                }
            }
        });
    }
}
