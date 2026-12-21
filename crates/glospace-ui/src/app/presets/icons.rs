// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
//! Font-independent editor icons with shared metrics and interaction colors.
use eframe::egui::{self, vec2, Ui};

#[derive(Clone, Copy)]
pub(in crate::app) enum Icon {
    New,
    Delete,
    Copy,
    Library,
    Bug,
}

pub(in crate::app) fn button(
    ui: &mut Ui,
    icon: Icon,
    enabled: bool,
    selected: bool,
    label: &str,
) -> egui::Response {
    let response = ui
        .add_enabled_ui(enabled, |ui| {
            ui.spacing_mut().button_padding = vec2(0., 0.);
            ui.add_sized(vec2(30., 30.), egui::Button::new("").selected(selected))
        })
        .inner
        .on_hover_text(label)
        .on_disabled_hover_text(label);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, label));
    let center = response.rect.center();
    let ink = ui
        .style()
        .interact(&response)
        .fg_stroke
        .color
        .gamma_multiply(if response.enabled() { 1. } else { 0.4 });
    let stroke = egui::Stroke::new(1.45, ink);
    let at = |x, y| center + vec2(x, y);
    let line = |x, y, a, b| ui.painter().line_segment([at(x, y), at(a, b)], stroke);
    let rect = |x, y, a, b| {
        ui.painter().rect_stroke(
            egui::Rect::from_min_max(at(x, y), at(a, b)),
            1.5,
            stroke,
            egui::StrokeKind::Middle,
        )
    };
    match icon {
        Icon::New => {
            line(-7., 0., 7., 0.);
            line(0., -7., 0., 7.);
        }
        Icon::Copy => {
            line(-7., 4., -7., -7.);
            line(-7., -7., 4., -7.);
            rect(-3., -3., 7., 7.);
        }
        Icon::Library => {
            for y in [-5., 0., 5.] {
                line(-7., y, 7., y);
            }
        }
        Icon::Delete => {
            rect(-5., -3., 5., 7.);
            line(-7., -5., 7., -5.);
            line(-2., -7., 2., -7.);
            for x in [-2., 2.] {
                line(x, -1., x, 5.);
            }
        }
        Icon::Bug => {
            ui.painter().rect_stroke(
                egui::Rect::from_min_max(at(-4.5, -4.), at(4.5, 7.)),
                4.,
                stroke,
                egui::StrokeKind::Middle,
            );
            line(-3., -4., 3., -4.);
            line(0., 0., 0., 7.);
            for s in [-1., 1.] {
                line(s * 1.5, -4., s * 4., -7.);
                for y in [-3., 1., 5.] {
                    line(s * 4.5, y, s * 7.5, y + (y - 1.) * 0.4);
                }
            }
        }
    }
    #[cfg(test)]
    ui.data_mut(|d| d.insert_temp(egui::Id::new(("editor-icon", label)), response.rect));
    response
}
