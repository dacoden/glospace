// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
use super::super::{GloSpaceApp, JobEffect, JobTask};
use crate::backend::{CliCommand, FirmwareCheckStatus};
use eframe::egui::{self, Color32, RichText};

impl GloSpaceApp {
    pub(crate) fn firmware_ui(&mut self, ui: &mut egui::Ui) {
        let Some(device) = self.selected_descriptor().cloned() else {
            return;
        };
        ui.heading("Firmware");
        ui.add_space(12.0);
        ui.label(
            self.firmware
                .get(&device.id)
                .map(String::as_str)
                .unwrap_or("Firmware information unavailable"),
        );
        ui.add_space(12.0);
        if let Some(report) = self.firmware_updates.get(&device.id) {
            let status_color = match report.status {
                FirmwareCheckStatus::UpToDate => Color32::LIGHT_GREEN,
                FirmwareCheckStatus::UpdateAvailable => Color32::YELLOW,
                FirmwareCheckStatus::UnsupportedDevice | FirmwareCheckStatus::NotChecked => {
                    Color32::GRAY
                }
                FirmwareCheckStatus::Offline | FirmwareCheckStatus::Error => Color32::LIGHT_RED,
            };
            ui.label(
                RichText::new(report.status.label())
                    .strong()
                    .color(status_color),
            );
            ui.label(&report.message);
            ui.add_space(6.0);
            egui::Grid::new("firmware-version-grid")
                .num_columns(4)
                .striped(true)
                .show(ui, |ui| {
                    ui.strong("Component");
                    ui.strong("Current");
                    ui.strong("Latest");
                    ui.strong("Status");
                    ui.end_row();
                    for component in &report.components {
                        ui.label(&component.component);
                        ui.monospace(&component.current);
                        ui.monospace(component.latest.as_deref().unwrap_or("Unavailable"));
                        if component.update_available {
                            ui.colored_label(Color32::YELLOW, "Update available");
                        } else if component.latest.is_some() {
                            ui.colored_label(Color32::LIGHT_GREEN, "Current");
                        } else {
                            ui.colored_label(Color32::GRAY, "Unknown");
                        }
                        ui.end_row();
                    }
                });
            ui.add_space(6.0);
            ui.hyperlink_to("Official Glorious firmware manifest", &report.manifest_url);
            ui.small(&report.compatibility);
        } else {
            ui.label("Update availability has not been checked.");
        }
        ui.add_space(12.0);
        if ui
            .add_enabled(
                !self.is_busy(),
                egui::Button::new("Refresh firmware and check updates"),
            )
            .clicked()
        {
            self.start_job(
                ui.ctx(),
                "Reading firmware",
                JobEffect::Refresh {
                    device_id: device.id.clone(),
                    connection_generation: self
                        .connection_generations
                        .get(&device.id)
                        .copied()
                        .unwrap_or_default(),
                },
                JobTask::Refresh(device.clone()),
            );
        }

        ui.add_space(12.0);
        if !glospace_core::MANUAL_CONFIGURATION {
            ui.label(glospace_core::OBSERVATION_ONLY);
            return;
        }
        ui.collapsing("Research archives", |ui| {
        ui.label("Firmware downloads are research-only: no extraction, updater execution, bootloader entry, or flashing.");
        ui.small("Official model matching and a local SHA-256 do not establish PCB revision compatibility or vendor authenticity.");
        if ui
            .add_enabled(
                !self.is_busy(),
                egui::Button::new("Discover official firmware artifacts"),
            )
            .clicked()
        {
            self.start_job(
                ui.ctx(),
                "Discovering firmware artifacts",
                JobEffect::Tool,
                JobTask::DiscoverFirmware(device.clone()),
            );
        }
        if let Some(discovery) = self.firmware_artifacts.get(&device.id) {
            for artifact in &discovery.artifacts {
                ui.label(format!("{:?}: {}", artifact.kind, artifact.provenance));
                ui.hyperlink_to("Official source", &artifact.url);
            }
            ui.colored_label(Color32::YELLOW, &discovery.warning);
            if ui
                .add_enabled(
                    !self.is_busy(),
                    egui::Button::new("Download firmware archive for research only (no flashing)"),
                )
                .clicked()
            {
                self.start_job(
                    ui.ctx(),
                    "Downloading firmware archive (no hardware writes)",
                    JobEffect::Tool,
                    JobTask::DownloadFirmware(device.clone()),
                );
            }
        }
        if let Some(receipt) = self.firmware_downloads.get(&device.id) {
            ui.collapsing(
                "Last download path, checksum and verification limits",
                |ui| {
                    ui.monospace(receipt);
                },
            );
        }

        });
        ui.separator();
        ui.collapsing("Calibration", |ui| {
            ui.small("Replaces the stored rest and full-press sensor references. No undo is known. Needed only after changing switches, after a firmware update or for keys that stopped responding.");
            ui.small("Start: keep every key released. Capture: press each key fully, typing is ignored. Confirm: save and resume typing. Never leave a capture unconfirmed.");
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(!self.is_busy(), egui::Button::new("Start"))
                    .clicked()
                {
                    self.start_tool(
                        ui.ctx(),
                        "Starting calibration",
                        vec![CliCommand::CalibrateFull],
                    );
                }
                if ui
                    .add_enabled(!self.is_busy(), egui::Button::new("Capture"))
                    .clicked()
                {
                    self.start_tool(
                        ui.ctx(),
                        "Capturing calibration",
                        vec![CliCommand::Calibrate { stage: 3 }],
                    );
                }
                if ui
                    .add_enabled(!self.is_busy(), egui::Button::new("Confirm"))
                    .clicked()
                {
                    self.start_tool(
                        ui.ctx(),
                        "Confirming calibration",
                        vec![CliCommand::Calibrate { stage: 4 }],
                    );
                }
            });
        });
        ui.separator();
        ui.collapsing("Actuation visualization", |ui| {
            ui.small("Shows how far a moving key is pressed, in 40 steps. Not a distance in mm. Keep GloSpace open until it finishes, because closing it cannot switch the mode off.");
            super::super::theme::slider(
                ui,
                egui::Slider::new(&mut self.visualization_seconds, 1..=60)
                    .suffix(" s")
                    .show_value(true),
            );
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(!self.is_busy(), egui::Button::new("Run"))
                    .clicked()
                {
                    self.start_tool(
                        ui.ctx(),
                        "Running visualization",
                        vec![CliCommand::Visualization {
                            enabled: true,
                            seconds: self.visualization_seconds,
                        }],
                    );
                }
                if ui
                    .add_enabled(!self.is_busy(), egui::Button::new("Stop"))
                    .clicked()
                {
                    self.start_tool(
                        ui.ctx(),
                        "Stopping visualization",
                        vec![CliCommand::Visualization {
                            enabled: false,
                            seconds: self.visualization_seconds,
                        }],
                    );
                }
            });

            ui.add_space(28.0);
        });
        if ui
            .add_enabled(
                !self.is_busy(),
                egui::Button::new(RichText::new("Reset device…").color(Color32::LIGHT_RED)),
            )
            .clicked()
        {
            self.confirm_reset = true;
        }
        if self.confirm_reset {
            egui::Window::new("Reset device")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .show(ui.ctx(), |ui| {
                    ui.label("Reset the selected device?");
                    ui.horizontal(|ui| {
                        if ui.button("Cancel").clicked() {
                            self.confirm_reset = false;
                        }
                        if ui
                            .button(RichText::new("Reset").color(Color32::LIGHT_RED))
                            .clicked()
                        {
                            self.confirm_reset = false;
                            self.start_tool(ui.ctx(), "Resetting device", vec![CliCommand::Reset]);
                        }
                    });
                });
        }
    }
}
