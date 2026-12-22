// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
use super::icons::{button, Icon};
use super::{drafts, Editor, GloSpaceApp, KeyboardLayout, Preset, PresetKind, PresetLighting};
use crate::app::{
    state::{NoticeKind, Scope},
    theme,
};
use eframe::egui;

/// Width of "Unsaved" plus its spacing at the body text size.
const FEEDBACK: f32 = 66.;

/// One short label on the selector row. Unsaved edits always win over an older
/// save. Neither word says anything about the connected keyboard.
pub(in crate::app) fn feedback(
    app: &mut GloSpaceApp,
    ui: &mut egui::Ui,
    scope: &Scope,
    dirty: bool,
) {
    if dirty {
        let text = egui::RichText::new("Unsaved").color(theme::palette(ui.visuals()).attention);
        ui.add(egui::Label::new(text).extend())
            .on_hover_text("These edits are kept only while GloSpace is open. Save to keep them.");
    } else if let Some(text) = app.notice_for(ui.ctx(), scope, NoticeKind::Saved) {
        ui.add(egui::Label::new(egui::RichText::new(text).weak()).extend())
            .on_hover_text("Saved on this computer. Nothing was sent to the keyboard.");
    }
}

impl Editor {
    pub(super) fn create(&mut self, app: &mut GloSpaceApp, duplicate: bool) -> Result<(), String> {
        let n = (1..)
            .find(|n| !app.config.presets.contains_key(&format!("preset-{n}")))
            .unwrap();
        let id = format!("preset-{n}");
        let mut preset = if duplicate {
            self.current(app)?
        } else {
            let layout = app
                .selected_device_id
                .as_ref()
                .and_then(|d| app.config.device(d))
                .map_or(KeyboardLayout::Iso, |s| s.profile().layout);
            let mut p = Preset::empty(format!("{} {n}", self.kind.label()), layout);
            p.kind = self.kind;
            if self.kind == PresetKind::Lighting {
                p.lighting = Some(PresetLighting::Zones {
                    keybed: Some(glospace_core::presets::Color {
                        rgb: [0, 203, 255],
                        brightness: 40,
                    }),
                    side: None,
                });
            }
            p
        };
        if duplicate {
            let suffix = format!(" · copy {n}");
            while preset.name.len() + suffix.len() > 128 {
                preset.name.pop();
            }
            preset.name.push_str(&suffix);
        }
        app.config.insert_preset(&id, preset)?;
        self.selected = id;
        Ok(())
    }

    pub(super) fn copy_to_context(&mut self, app: &mut GloSpaceApp) -> Result<(), String> {
        if self.selected.is_empty() || self.profile_dirty(app) || app.is_busy() {
            return Err("Finish the current profile draft or operation first.".into());
        }
        let mut copy = self.current(app)?;
        let base = self.baseline(app)?;
        if copy.layout != base.layout {
            return Err("Match the profile and preset layouts.".into());
        }
        if self.kind == PresetKind::Mapping {
            copy.bindings = glospace_core::mapping::merge(&base.bindings, &copy.bindings)?;
        }
        copy.name = base.name;
        copy.description = base.description;
        copy.validate()?;
        self.selected.clear();
        self.stage(app, copy);
        self.draft_epoch = self.draft_epoch.wrapping_add(1);
        app.revision = app.revision.wrapping_add(1);
        let scope = self.scope(app);
        app.notify(scope, "Copied to Profile settings · Save to keep");
        Ok(())
    }

    fn edit_menu(&mut self, app: &mut GloSpaceApp, ui: &mut egui::Ui) {
        let Some(saved) = app.config.presets.get(&self.selected) else {
            return;
        };
        let id = &self.selected;
        let mut copy = false;
        ui.push_id(("metadata", id), |ui| {
            crate::app::views::edit_menu(ui, "Edit preset", |ui| {
                ui.set_width(232.);
                let draft = self
                    .drafts
                    .entry(id.clone())
                    .or_insert_with(|| saved.clone());
                ui.strong("Edit preset");
                ui.label("Name");
                let mut changed = ui.text_edit_singleline(&mut draft.name).changed();
                ui.horizontal(|ui| {
                    ui.label("Layout");
                    for layout in KeyboardLayout::ALL {
                        changed |= crate::app::theme::choice(
                            ui,
                            &mut draft.layout,
                            layout,
                            layout.label(),
                        )
                        .changed();
                    }
                });
                if ui
                    .button("Copy to Profile settings")
                    .on_hover_text(
                        "Open a local draft for this profile and layer. Nothing is sent.",
                    )
                    .clicked()
                {
                    copy = true;
                    ui.close();
                }
                if !drafts::equivalent(draft, saved) && ui.button("Discard draft").clicked() {
                    *draft = saved.clone();
                    self.draft_epoch = self.draft_epoch.wrapping_add(1);
                    changed = true;
                    ui.close();
                }
                if changed {
                    app.revision = app.revision.wrapping_add(1);
                    ui.ctx().request_repaint();
                }
            });
        });
        if copy {
            if let Err(reason) = self.copy_to_context(app) {
                app.report(self.scope(app), reason);
            }
        }
    }

    fn delete_menu(&mut self, app: &mut GloSpaceApp, ui: &mut egui::Ui) {
        let saved = app.config.presets.get(&self.selected);
        let button = button(ui, Icon::Delete, saved.is_some(), false, "Delete preset");
        let Some(saved) = saved else {
            return;
        };
        let mut delete = false;
        egui::Popup::menu(&button).show(|ui| {
            ui.vertical(|ui| {
                ui.set_max_width(240.);
                ui.label(format!("Delete “{}” and its draft?", saved.name));
                if ui.button("Confirm delete").clicked() {
                    delete = true;
                    ui.close();
                }
            });
        });
        if delete {
            let result = app.config.delete_preset(&self.selected);
            if result.is_ok() {
                self.draft_epoch = self.draft_epoch.wrapping_add(1);
                self.drafts.remove(&self.selected);
                self.sources.retain(|_, v| v != &self.selected);
                self.selected.clear();
            }
            let ok = result.is_ok();
            self.mutation(app, result);
            if ok && !app.save_failed {
                app.notify(self.scope(app), "Deleted");
            }
        }
    }

    pub(super) fn toolbar(&mut self, app: &mut GloSpaceApp, ui: &mut egui::Ui) {
        ui.horizontal_top(|ui| {
            let width = (ui.available_width() - 168.).max(95.);
            ui.allocate_ui_with_layout(
                egui::vec2(width, 0.),
                egui::Layout::left_to_right(egui::Align::Center).with_main_wrap(true),
                |ui| {
                    let profile_draft = self.selected.is_empty() && self.profile_dirty(app);
                    // On small windows the active tab already identifies the page.
                    // Keep the selector, edit icon and four tools on the same row.
                    if width >= 335. {
                        ui.heading(self.kind.label());
                    }
                    let name = self
                        .drafts
                        .get(&self.selected)
                        .or_else(|| app.config.presets.get(&self.selected))
                        .map_or("Profile settings", |p| p.name.as_str())
                        .to_owned();
                    let selector = egui::ComboBox::from_id_salt("preset-library")
                        .selected_text(&name)
                        // Always leave room for the feedback label, so it never moves
                        // the selector or wraps onto a second row.
                        .width(
                            (ui.available_size_before_wrap().x
                                - 48.
                                - FEEDBACK
                                - if profile_draft { 74. } else { 0. })
                            .clamp(66., 200.),
                        )
                        .truncate()
                        .show_ui(ui, |ui| {
                            let mut chosen = self.selected.clone();
                            crate::app::theme::choice(
                                ui,
                                &mut chosen,
                                String::new(),
                                "Profile settings",
                            );
                            for (id, preset) in app
                                .config
                                .presets
                                .iter()
                                .filter(|(_, p)| p.kind == self.kind)
                            {
                                let edited = self.library_dirty(&app.config, id);
                                let mut label = egui::RichText::new(&preset.name);
                                if edited {
                                    label = label.color(theme::palette(ui.visuals()).attention);
                                }
                                crate::app::theme::choice(ui, &mut chosen, id.clone(), label)
                                    .on_hover_text(if edited {
                                        format!("{id} · Unsaved")
                                    } else {
                                        id.clone()
                                    });
                            }
                            self.selected = chosen;
                        });
                    #[cfg(test)]
                    ui.data_mut(|d| {
                        d.insert_temp(egui::Id::new("source-rect"), selector.response.rect)
                    });
                    selector.response.on_hover_text(name);
                    self.edit_menu(app, ui);
                    let dirty = self.dirty(app);
                    feedback(app, ui, &self.scope(app), dirty);
                    if profile_draft
                        && ui
                            .small_button("Discard")
                            .on_hover_text("Discard draft and return to the saved profile")
                            .clicked()
                    {
                        self.discard_profile(app);
                        app.revision = app.revision.wrapping_add(1);
                    }
                },
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                ui.spacing_mut().item_spacing.x = 5.;
                if button(
                    ui,
                    Icon::Library,
                    true,
                    self.library_open,
                    "Preset library, import and export",
                )
                .clicked()
                {
                    self.library_open = !self.library_open;
                }
                let copy = if self.selected.is_empty() {
                    "Save profile draft as a new preset"
                } else {
                    "Duplicate current preset, including edits"
                };
                let available = if self.selected.is_empty() {
                    app.editor_context().is_some()
                } else {
                    app.config.presets.contains_key(&self.selected)
                };
                let duplicate = button(ui, Icon::Copy, available, false, copy).clicked();
                let target = self.selected.clone();
                ui.push_id(("delete", target), |ui| self.delete_menu(app, ui));
                if button(ui, Icon::New, true, false, "New preset").clicked() || duplicate {
                    let result = self.create(app, duplicate);
                    self.mutation(app, result);
                }
            });
        });
    }
}
