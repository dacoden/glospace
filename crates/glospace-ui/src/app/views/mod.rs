// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
mod device_card;
mod firmware;
mod navigation;
mod overview;
pub(super) mod performance;
pub(super) mod settings;

use eframe::egui;

/// Same square-and-pen affordance for context names and preset metadata.
pub(super) fn edit_menu(
    ui: &mut egui::Ui,
    label: &str,
    contents: impl FnOnce(&mut egui::Ui),
) -> bool {
    let response = ui
        .add(egui::Button::new(egui::RichText::new("🖊").size(15.)).min_size(egui::vec2(30., 29.)))
        .on_hover_text(label);
    let center = response.rect.center();
    let ink = ui.style().interact(&response).fg_stroke;
    let points = [(0., -7.), (-8., -7.), (-8., 8.), (7., 8.), (7., 0.)];
    ui.painter().add(egui::Shape::line(
        points.map(|(x, y)| center + egui::vec2(x, y)).to_vec(),
        ink,
    ));
    egui::Popup::menu(&response)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            ui.vertical(contents);
        })
        .is_some()
}

/// Keep related controls together, stacking them when each half would wrap.
pub(super) fn paired(
    ui: &mut egui::Ui,
    left: impl FnOnce(&mut egui::Ui),
    right: impl FnOnce(&mut egui::Ui),
) {
    if ui.available_width() >= 610. {
        ui.columns(2, |cols| {
            left(&mut cols[0]);
            right(&mut cols[1]);
        });
    } else {
        left(ui);
        right(ui);
    }
}
