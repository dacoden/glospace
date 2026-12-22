// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
use super::super::{GloSpaceApp, JobEffect, JobTask};
use crate::model::KeyboardLayout;
use eframe::egui;

impl GloSpaceApp {
    pub(crate) fn overview_ui(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.heading(if self.selected_descriptor().is_none() {
                "Choose a device"
            } else {
                "Connected devices"
            });
            if ui
                .add_enabled(!self.is_busy(), egui::Button::new("Refresh"))
                .clicked()
            {
                self.start_job(
                    ui.ctx(),
                    "Discovering devices",
                    JobEffect::Discover,
                    JobTask::Discover,
                );
            }
        });
        ui.add_space(10.0);

        let mut select = None;
        if self.devices.is_empty() && !self.is_busy() {
            ui.strong("No compatible device detected");
            ui.label("Connect your keyboard and choose Refresh. Your local settings are retained.");
        }
        let (columns, width) = super::device_card::columns(ui.available_width());
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing = egui::Vec2::splat(super::device_card::GAP);
            for row in self.devices.chunks(columns) {
                ui.horizontal(|ui| {
                    for device in row {
                        let selected =
                            self.selected_device_id.as_deref() == Some(device.id.as_str());
                        let available = !self.is_busy() && self.unique_device(&device.id).is_some();
                        let clicked = ui
                            .push_id((&device.id, &device.path), |ui| {
                                super::device_card::show(ui, width, device, selected, available)
                            })
                            .inner
                            .on_disabled_hover_text("Busy or ambiguous device identity")
                            .clicked();
                        if clicked {
                            select = Some(device.id.clone());
                        }
                    }
                });
            }
        });
        if let Some(id) = select {
            self.select_device(ui.ctx(), &id);
        }

        let Some(id) = self.selected_device_id.clone() else {
            return;
        };
        let Some(settings) = self.config.device(&id) else {
            return;
        };
        let original = settings.profile().layout;
        let editing = self
            .preset_editor
            .has_layer_draft(&id, settings.selected_profile)
            || self
                .lighting_preset_editor
                .has_layer_draft(&id, settings.selected_profile)
            || self
                .mapping_editor
                .has_layer_draft(&id, settings.selected_profile)
            || settings
                .profile()
                .layers
                .iter()
                .any(|l| !l.bindings.is_empty())
            || settings.profile().lighting_effect.is_some()
            || settings.profile().layers.iter().any(|l| {
                [&l.lighting, &l.retained_lighting]
                    .into_iter()
                    .flatten()
                    .any(|effect| {
                        !matches!(
                            effect,
                            glospace_core::presets::PresetLighting::Solid { .. }
                                | glospace_core::presets::PresetLighting::Zones { .. }
                        )
                    })
            });
        let mut layout = original;
        let assigned = [
            glospace_core::presets::PresetKind::Performance,
            glospace_core::presets::PresetKind::Lighting,
            glospace_core::presets::PresetKind::Mapping,
        ]
        .into_iter()
        .any(|kind| {
            self.config
                .assignments(kind)
                .get(&id)
                .is_some_and(|slots| slots.contains_key(&(settings.selected_profile as u8)))
        });
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            ui.label("Profile layout");
            ui.add_enabled_ui(!assigned && !editing, |ui| {
                egui::ComboBox::from_id_salt("overview-layout")
                    .selected_text(layout.label())
                    .show_ui(ui, |ui| {
                        for option in KeyboardLayout::ALL {
                            crate::app::theme::choice(ui, &mut layout, option, option.label());
                        }
                    });
            })
            .response
            .on_disabled_hover_text(if editing {
                "Resolve drafts, key mappings and layout-specific lighting before changing layout."
            } else {
                "Remove this profile’s CLI preset assignments before changing layout."
            });
        });
        if layout != original && !assigned {
            if let Some(settings) = self.config.device_mut(&id) {
                settings.profile_mut().layout = layout;
                self.record_change();
            }
        }
        ui.collapsing("Local storage", |ui| {
            ui.monospace(self.config_path.display().to_string());
        });
    }
}
