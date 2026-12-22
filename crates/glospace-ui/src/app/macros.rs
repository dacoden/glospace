// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
//! Local library and a single isolated draft. No HID or execution interface.
mod recording;
#[cfg(test)]
mod tests;
use super::{
    presets::{
        feedback,
        icons::{button, Icon},
    },
    state::Scope,
    GloSpaceApp, Page,
};
use eframe::egui;
use glospace_core::{
    macros::{self, Event, MacroId, Sequence},
    mapping::Action,
    model::AppConfig,
};
use std::path::Path;

#[derive(Default)]
pub(super) struct Editor {
    draft: Option<Draft>,
    file: String,
    library: bool,
    debug: bool,
    delete: bool,
    capture: Option<recording::Capture>,
}
struct Draft {
    id: MacroId,
    original: Option<Sequence>,
    seq: Sequence,
    input: Action,
    delay: u16,
}
impl Draft {
    fn new(id: MacroId, seq: Sequence, saved: bool) -> Self {
        Self {
            id,
            original: saved.then(|| seq.clone()),
            seq,
            input: Action::decode([0, 0, 4, 0]),
            delay: 50,
        }
    }
    fn dirty(&self) -> bool {
        self.original.as_ref() != Some(&self.seq)
    }
}

impl GloSpaceApp {
    pub(super) fn macros_page(&mut self, ui: &mut egui::Ui, h: f32) {
        let mut editor = std::mem::take(&mut self.macro_editor);
        editor.ui(self, ui, h);
        self.macro_editor = editor;
    }
}
fn commit(
    app: &mut GloSpaceApp,
    change: impl FnOnce(&mut AppConfig) -> Result<(), String>,
) -> Result<(), String> {
    let baseline = app.saved_config.as_ref().ok_or("Saving unavailable")?;
    let mut next = app.config.clone();
    change(&mut next)?;
    next.save_if_unchanged(&app.config_path, baseline)?;
    app.saved_config = Some(next.clone());
    app.config = next;
    app.save_after = None;
    app.save_failed = false;
    app.revision = app.revision.wrapping_add(1);
    Ok(())
}
impl Editor {
    fn choose(&mut self, cfg: &AppConfig, id: Option<MacroId>) {
        self.draft = id.and_then(|id| cfg.macros.get(&id).map(|s| Draft::new(id, s.clone(), true)));
        self.delete = false;
    }
    fn toolbar(&mut self, app: &mut GloSpaceApp, ui: &mut egui::Ui) {
        let dirty = self.draft.as_ref().is_some_and(Draft::dirty);
        let busy = app.is_busy();
        let writable = app.saved_config.is_some() && !busy;
        let mut selected = self.draft.as_ref().map(|d| d.id);
        ui.horizontal_wrapped(|ui| {
            ui.add_enabled_ui(!dirty && !app.config.macros.is_empty(), |ui| {
                egui::ComboBox::from_id_salt("macro-choice")
                    .width((ui.available_width() - 252.).clamp(100., 230.))
                    .selected_text(
                        self.draft
                            .as_ref()
                            .map_or("Select a macro", |d| d.seq.name.as_str()),
                    )
                    .show_ui(ui, |ui| {
                        for (&id, seq) in &app.config.macros {
                            crate::app::theme::choice(ui, &mut selected, Some(id), &seq.name)
                                .on_hover_text(id.to_string());
                        }
                    });
            });
            if selected != self.draft.as_ref().map(|d| d.id) {
                self.choose(&app.config, selected);
            }
            if let Some(id) = selected {
                feedback(app, ui, &Scope::Macro(id), dirty);
            }
            if dirty
                && ui
                    .small_button("Discard")
                    .on_hover_text("Discard edits")
                    .clicked()
            {
                self.choose(&app.config, selected);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if button(ui, Icon::Library, true, self.library, "Import and export").clicked() {
                    self.library = !self.library;
                }
                if button(
                    ui,
                    Icon::Copy,
                    selected.is_some() && !dirty,
                    false,
                    "Duplicate macro",
                )
                .clicked()
                {
                    if let Some(d) = &mut self.draft {
                        d.id = MacroId::fresh();
                        d.original = None;
                        d.seq.name.push_str(" · copy");
                        self.delete = false;
                    }
                }
                if button(
                    ui,
                    Icon::Delete,
                    writable && selected.is_some() && !dirty,
                    self.delete,
                    "Delete macro",
                )
                .clicked()
                {
                    self.delete = !self.delete;
                }
                if button(ui, Icon::New, !dirty, false, "New macro").clicked() {
                    self.draft = Some(Draft::new(
                        MacroId::fresh(),
                        Sequence {
                            name: format!("Macro {}", app.config.macros.len() + 1),
                            events: vec![],
                        },
                        false,
                    ));
                    self.delete = false;
                }
            });
        });
        if self.delete && !dirty {
            if let Some(id) = selected {
                if app.config.macro_references(id) > 0 || app.draft_references(id) {
                    ui.label("Remove references from mappings and drafts before deleting.");
                } else if ui
                    .add_enabled(writable, egui::Button::new("Delete this saved macro"))
                    .clicked()
                {
                    match commit(app, |cfg| cfg.delete_macro(id)) {
                        Ok(()) => {
                            self.choose(&app.config, None);
                            app.notify(Scope::Page(Page::Macros), "Deleted");
                        }
                        Err(e) => app.report(Scope::Page(Page::Macros), e),
                    }
                }
            }
        }
        if self.library {
            ui.horizontal_wrapped(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.file).hint_text("Macro JSON path"));
                if ui
                    .add_enabled(!dirty, egui::Button::new("Import"))
                    .clicked()
                {
                    match macros::import(Path::new(self.file.trim())) {
                        Ok((id, seq)) => {
                            let id = if app.config.macros.contains_key(&id) {
                                app.notify(
                                    Scope::Page(Page::Macros),
                                    "ID already exists · Imported as a new copy",
                                );
                                MacroId::fresh()
                            } else {
                                id
                            };
                            self.draft = Some(Draft::new(id, seq, false));
                            self.delete = false;
                        }
                        Err(e) => app.report(Scope::Page(Page::Macros), e),
                    }
                }
                if let Some(d) = &self.draft {
                    if ui.button("Export draft").clicked() {
                        match macros::export(Path::new(self.file.trim()), d.id, &d.seq) {
                            Ok(()) => app.notify(Scope::Page(Page::Macros), "Exported"),
                            Err(e) => app.report(Scope::Page(Page::Macros), e),
                        }
                    }
                }
            });
        }
    }

    fn ui(&mut self, app: &mut GloSpaceApp, ui: &mut egui::Ui, h: f32) {
        if self.draft.is_none() {
            self.choose(&app.config, app.config.macros.keys().next().copied());
        }
        self.toolbar(app, ui);
        ui.separator();
        let available = (h - (ui.cursor().min.y - ui.min_rect().min.y) - 48.).max(80.);
        let Some(d) = &mut self.draft else {
            ui.allocate_ui(egui::vec2(ui.available_width(), available), |ui| {
                ui.centered_and_justified(|ui| {
                    ui.label("Create a macro with + or import one from the library.");
                });
            });
            return;
        };
        let refs = app.config.macro_references(d.id);
        let begin = egui::ScrollArea::vertical()
            .id_salt(d.id.to_string())
            .max_height(available)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let margin = ((ui.available_width() - 820.) / 2.).max(0.);
                ui.horizontal_top(|ui| {
                    ui.add_space(margin);
                    ui.vertical(|ui| {
                        ui.set_width((ui.available_width() - margin).max(240.));
                        ui.push_id(d.id.to_string(), |ui| edit(ui, d, refs)).inner
                    })
                    .inner
                })
                .inner
            })
            .inner;
        ui.separator();
        let valid = d.seq.encode();
        let can_save = valid.is_ok() && d.dirty() && app.saved_config.is_some() && !app.is_busy();
        if begin {
            ui.memory_mut(|m| m.stop_text_input());
            self.capture = Some(recording::Capture::new(ui.ctx().cumulative_frame_nr()));
            ui.ctx().request_repaint();
        }
        ui.horizontal(|ui| {
            if button(ui, Icon::Bug, true, self.debug, "Debug").clicked() {
                self.debug = !self.debug;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add_enabled(can_save, egui::Button::new("Save"))
                    .clicked()
                {
                    match commit(app, |cfg| {
                        cfg.save_macro(d.id, d.seq.clone(), d.original.as_ref())
                    }) {
                        Ok(()) => {
                            d.original = Some(d.seq.clone());
                            app.notify_saved(Scope::Macro(d.id));
                        }
                        Err(e) => app.report(Scope::Page(Page::Macros), e),
                    }
                }
                let hint = if d.seq.events.is_empty() {
                    "Add or record events"
                } else if let Err(e) = &valid {
                    e.as_str()
                } else {
                    "Assign in Key Mapping · Local only"
                };
                ui.add(egui::Label::new(hint).truncate())
                    .on_hover_text(hint);
            });
        });
        if self.debug {
            egui::Window::new("Macros · Debug").open(&mut self.debug).vscroll(true).show(ui.ctx(), |ui| {
                ui.label(format!("{} · {} saved references", d.id, refs));
                ui.label("No verified vacant slot. Physical upload, verification and key assignment unavailable. No hardware receipt.");
                ui.label("Global RF slots 1–39 · 256 bytes each. Slot zero excluded. Each binding chooses its own mode. No automatic replay.");
                if let Ok(stream) = valid {
                    let n = stream.bytes().len();
                    ui.label(format!("{n} logical bytes · {} pages · {} bytes rewritten including uncertain padding",
                        n.div_ceil(macros::PAGE), macros::write_extent(n).unwrap()));
                    ui.label("RF counter ticks per delay at 2 / 4 / 8 kHz. The nominal 2 kHz path may halve the delay. Long delays use the RF word layout. Physical time is unverified.");
                    for (i, e) in d.seq.events.iter().enumerate() {
                        let ticks = [2000, 4000, 8000].map(|hz| macros::wired_ticks(e.delay_ms, hz).unwrap());
                        ui.small(format!("{} · {} ms → {ticks:?} ticks", i + 1, e.delay_ms));
                    }
                    ui.monospace(format!("{:02x?}", stream.bytes()));
                }
            });
        }
    }
}

fn input_picker(ui: &mut egui::Ui, input: &mut Action) {
    egui::ComboBox::from_id_salt("input")
        .width(110.)
        .selected_text(input.label())
        .show_ui(ui, |ui| {
            let mut prev = "";
            for (action, category, name) in macros::inputs() {
                if category != prev {
                    ui.strong(category);
                    prev = category;
                }
                crate::app::theme::choice(ui, input, action, name);
            }
        });
}

enum Edit {
    Move(usize),
    Duplicate,
    Remove,
}
fn modify(events: &mut Vec<Event>, index: usize, op: Edit) {
    match op {
        Edit::Move(to) => events.swap(index, to),
        Edit::Duplicate => events.insert(index + 1, events[index]),
        Edit::Remove => {
            events.remove(index);
        }
    }
}
fn edit(ui: &mut egui::Ui, d: &mut Draft, refs: usize) -> bool {
    let mut record = false;
    ui.horizontal_wrapped(|ui| {
        ui.label("Name");
        ui.add(
            egui::TextEdit::singleline(&mut d.seq.name)
                .desired_width(200.)
                .char_limit(128),
        );
        if refs > 0 {
            ui.small(format!("Shared by {refs} saved bindings"));
        }
    });
    let count = d.seq.events.len();
    ui.horizontal_wrapped(|ui| {
        ui.strong(format!("{count} events"));
        ui.label(format!("{} ms per pass", d.seq.duration_ms()));
        ui.label(format!("{} / {} bytes", d.seq.bytes(), macros::MAX_DATA));
        record = ui
            .add_enabled(count < macros::MAX_EVENTS, egui::Button::new("Record keys"))
            .on_hover_text("Append focused keystrokes to this draft")
            .clicked();
    });
    ui.separator();
    ui.horizontal_wrapped(|ui| {
        input_picker(ui, &mut d.input);
        ui.label("Delay after");
        ui.add(
            egui::DragValue::new(&mut d.delay)
                .range(1..=65535)
                .suffix(" ms"),
        );
        for (label, edges) in [
            ("Tap", &[true, false][..]),
            ("Press", &[true]),
            ("Release", &[false]),
        ] {
            if ui
                .add_enabled(
                    count + edges.len() <= macros::MAX_EVENTS,
                    egui::Button::new(label),
                )
                .clicked()
            {
                d.seq.events.extend(edges.iter().map(|&press| Event {
                    input: d.input,
                    press,
                    delay_ms: d.delay,
                }));
            }
        }
    });
    let mut change = None;
    for (i, e) in d.seq.events.iter_mut().enumerate() {
        ui.push_id(i, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(format!("{:02}", i + 1));
                input_picker(ui, &mut e.input);
                if ui
                    .button(if e.press { "Press" } else { "Release" })
                    .on_hover_text("Switch press or release")
                    .clicked()
                {
                    e.press = !e.press;
                }
                ui.add(
                    egui::DragValue::new(&mut e.delay_ms)
                        .range(1..=65535)
                        .suffix(" ms"),
                )
                .on_hover_text("Delay after this event");
                for (symbol, tooltip, enabled, op) in [
                    ("↑", "Move earlier", i > 0, Edit::Move(i.saturating_sub(1))),
                    ("↓", "Move later", i + 1 < count, Edit::Move(i + 1)),
                    (
                        "⧉",
                        "Duplicate",
                        count < macros::MAX_EVENTS,
                        Edit::Duplicate,
                    ),
                    ("×", "Remove", true, Edit::Remove),
                ] {
                    if ui
                        .add_enabled(enabled, egui::Button::new(symbol))
                        .on_hover_text(tooltip)
                        .clicked()
                    {
                        change = Some((i, op));
                    }
                }
            });
        });
    }
    if let Some((index, op)) = change {
        modify(&mut d.seq.events, index, op);
    }
    record
}
