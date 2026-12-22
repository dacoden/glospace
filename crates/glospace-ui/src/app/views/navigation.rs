// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
use super::super::{theme, GloSpaceApp, Page};
use eframe::egui::{self, RichText};

impl GloSpaceApp {
    pub(crate) fn header(&mut self, ui: &mut egui::Ui, margin: f32) {
        let connected = self.selected_descriptor().is_some();
        let old = self.page;
        if !connected && self.page != Page::Settings {
            self.page = Page::Overview;
        }
        ui.horizontal_top(|ui| {
            ui.add_space(margin);
            let width = (ui.available_width() - 72.).max(80.);
            ui.allocate_ui_with_layout(
                egui::vec2(width, 30.),
                egui::Layout::left_to_right(egui::Align::Center).with_main_wrap(true),
                |ui| {
                    ui.label(RichText::new("GloSpace").size(21.).strong());
                    ui.add_space(-2.);
                    theme::stage_badge(ui);
                    ui.add_space(4.);
                    if connected {
                        for (page, label) in Page::DEVICE_PAGES {
                            crate::app::theme::choice(ui, &mut self.page, page, label);
                        }
                    }
                },
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                ui.add_space(5.);
                let settings = self.page == Page::Settings;
                if ui
                    .add(egui::Button::new(RichText::new("⚙").size(20.)).selected(settings))
                    .on_hover_text("Settings")
                    .clicked()
                {
                    self.page = if settings {
                        if connected {
                            self.before_settings
                        } else {
                            Page::Overview
                        }
                    } else {
                        self.before_settings = self.page;
                        Page::Settings
                    };
                }
            });
        });
        if old != self.page {
            self.cancel_consent();
        }
    }

    pub(crate) fn context_bar(&mut self, ui: &mut egui::Ui) {
        if self.selected_descriptor().is_some() && self.page != Page::Settings {
            ui.horizontal_wrapped(|ui| self.device_bar(ui));
        }
    }

    fn device_bar(&mut self, ui: &mut egui::Ui) {
        let Some(device) = self.selected_descriptor() else {
            return;
        };
        ui.strong(&device.name);
        let Some((id, p, l)) = self.editor_context() else {
            return;
        };
        let settings = self.config.device_mut(&id).unwrap();
        let mut next = (p, l);
        let mut renamed = false;
        ui.push_id((&id, p, l), |ui| {
            let profile_name = |i: usize| {
                let name = &settings.profiles[i].name;
                let default = format!("Profile {}", i + 1);
                if name.is_empty() || name == &default {
                    default
                } else {
                    format!("P{} · {name}", i + 1)
                }
            };
            egui::ComboBox::from_id_salt("profile")
                .selected_text(profile_name(p))
                .width(130.)
                .truncate()
                .show_ui(ui, |ui| {
                    for i in 0..settings.profiles.len() {
                        crate::app::theme::choice(ui, &mut next.0, i, profile_name(i));
                    }
                });
            if self.page == Page::Overview {
                renamed |= rename(ui, "profile", &mut settings.profile_mut().name);
            }
            let layer_name = |i: usize| {
                let name = &settings.profile().layers[i].name;
                if name.is_empty() {
                    format!("Layer {}", i + 1)
                } else {
                    format!("L{} · {name}", i + 1)
                }
            };
            egui::ComboBox::from_id_salt("layer")
                .selected_text(layer_name(l))
                .width(110.)
                .truncate()
                .show_ui(ui, |ui| {
                    for i in 0..settings.profile().layers.len() {
                        crate::app::theme::choice(ui, &mut next.1, i, layer_name(i));
                    }
                });
            if self.page == Page::Overview {
                renamed |= rename(ui, "layer", &mut settings.layer_mut().name);
            }
        });
        if next.0 != p {
            next.1 = settings.profiles[next.0].selected_layer;
        }
        match self.hardware_profiles.get(&id).copied() {
            Some(active) if active != (p, l) => {
                if ui
                    .button(format!(
                        "Return to active P{} / L{}",
                        active.0 + 1,
                        active.1 + 1
                    ))
                    .on_hover_text("Viewing another draft. Switch on the keyboard to apply it.")
                    .clicked()
                {
                    next = active;
                }
            }
            Some(_) => {
                ui.small("Active");
            }
            None => {
                ui.small("Waiting for keyboard");
            }
        }
        if next != (p, l) {
            self.select_editing_pair(&id, next);
        }
        if renamed || next != (p, l) {
            self.record_change();
        }
        if self.page == Page::Overview
            && self
                .saved_config
                .as_ref()
                .is_some_and(|s| s != &self.config)
            && self.save_after.is_none()
            && ui
                .button("Save local changes")
                .on_hover_text(
                    "Save the current profile selection and edits. Nothing will be sent.",
                )
                .clicked()
        {
            self.save_config(Some(crate::app::state::Scope::Page(Page::Overview)));
        }
    }
}

fn rename(ui: &mut egui::Ui, kind: &str, name: &mut String) -> bool {
    let mut changed = false;
    ui.push_id(kind, |ui| {
        let id = ui.id().with("rename");
        let open = super::edit_menu(ui, &format!("Rename {kind}"), |ui| {
            ui.label(format!("Rename {kind}"));
            let mut value = ui
                .data_mut(|d| d.get_temp::<String>(id))
                .unwrap_or_else(|| name.clone());
            let response = ui.add(
                egui::TextEdit::singleline(&mut value)
                    .char_limit(48)
                    .desired_width(180.),
            );
            if !value.trim().is_empty()
                && (ui.button("Save").clicked()
                    || (response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))))
            {
                changed = name != value.trim();
                *name = value.trim().into();
                ui.close();
            }
            ui.data_mut(|d| d.insert_temp(id, value));
        });
        if !open {
            ui.data_mut(|d| d.remove::<String>(id));
        }
    });
    changed
}
