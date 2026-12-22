// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
use super::super::{brightness, theme, GloSpaceApp};
use crate::model::{Preferences, PreviewRate, Theme};
use eframe::egui;

pub(in crate::app) fn presentation(ui: &egui::Ui, prefs: Preferences) {
    let id = egui::Id::new("presentation");
    let previous = ui.data(|d| d.get_temp::<Preferences>(id));
    if previous == Some(prefs) {
        return;
    }
    if previous.is_none_or(|p| p.theme != prefs.theme) {
        ui.ctx().set_theme(match prefs.theme {
            Theme::System => egui::ThemePreference::System,
            Theme::Dark => egui::ThemePreference::Dark,
            Theme::Light => egui::ThemePreference::Light,
        });
    }
    if previous.is_none_or(|p| p.scale_percent != prefs.scale_percent) {
        ui.ctx().set_zoom_factor(prefs.scale_percent as f32 / 100.);
    }
    if previous.is_none_or(|p| p.compact != prefs.compact) {
        theme::install(ui.ctx(), prefs.compact);
    }
    brightness::set_core_mode(ui, prefs.core_brightness);
    ui.data_mut(|d| d.insert_temp(id, prefs));
}

pub(in crate::app) fn preview_rate(ui: &egui::Ui) -> PreviewRate {
    ui.data(|d| d.get_temp::<Preferences>(egui::Id::new("presentation")))
        .unwrap_or_default()
        .preview_rate
}

impl GloSpaceApp {
    pub(in crate::app) fn settings_ui(&mut self, ui: &mut egui::Ui) {
        let prefs = &mut self.config.preferences;
        let before = *prefs;
        ui.heading("Appearance");
        ui.horizontal_wrapped(|ui| {
            for (value, label) in [
                (Theme::System, "System"),
                (Theme::Dark, "Dark"),
                (Theme::Light, "Light"),
            ] {
                crate::app::theme::choice(ui, &mut prefs.theme, value, label);
            }
        });
        theme::slider(
            ui,
            egui::Slider::new(&mut prefs.scale_percent, 80..=150)
                .step_by(5.)
                .suffix("%")
                .text("Interface scale"),
        );
        ui.checkbox(&mut prefs.compact, "Compact spacing");
        ui.separator();
        ui.heading("Lighting preview");
        ui.horizontal_wrapped(|ui| {
            for (value, label) in [
                (PreviewRate::Disabled, "Animations off"),
                (PreviewRate::Fps30, "30 FPS"),
                (PreviewRate::Fps60, "60 FPS"),
            ] {
                crate::app::theme::choice(ui, &mut prefs.preview_rate, value, label);
            }
        });

        ui.separator();
        ui.heading("Advanced lighting");
        ui.checkbox(&mut prefs.core_brightness, "CORE-compatible brightness").on_hover_text("The standard scale reaches maximum output at 100%. CORE peaks at 95%. Switching scales preserves saved lighting.");
        if *prefs != before {
            self.record_change();
            ui.ctx().request_repaint();
        }
    }
}
