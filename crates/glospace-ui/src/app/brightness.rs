// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
//! Translate only user edits. Config, preset and operation fields stay in CORE units.
use crate::model::BaseBrightness;
use eframe::egui;

pub(super) fn gain(raw: u8) -> u8 {
    BaseBrightness::from_core(raw).map_or(0, BaseBrightness::gain)
}

pub(super) fn side(ui: &mut egui::Ui, raw: &mut u8) {
    ui.add(egui::Slider::new(raw, 0..=100).text("Side brightness % (CORE)"));
}

pub(super) fn base(ui: &mut egui::Ui, raw: &mut u8) {
    let id = ui.make_persistent_id("core-brightness");
    let core = core_mode(ui);
    let Ok(before) = BaseBrightness::from_core(*raw) else {
        ui.label("Invalid brightness");
        return;
    };
    // Retain the requested value while dragging across a bin. Merely switching
    // units or displaying legacy level 20 (gain 71) must never rewrite it.
    let slider_id = id.with(core);
    let mut percent = ui
        .data(|d| d.get_temp::<(u8, u8)>(slider_id))
        .filter(|&(saved, _)| saved == *raw)
        .map_or_else(
            || if core { *raw } else { before.gain() },
            |(_, value)| value,
        );
    let label = if core { "CORE %" } else { "Brightness %" };
    if ui
        .add(egui::Slider::new(&mut percent, 0..=100).text(label))
        .changed()
    {
        *raw = if core {
            percent
        } else {
            BaseBrightness::from_gain(percent)
                .expect("slider in range")
                .core_percent()
        };
        ui.data_mut(|d| d.insert_temp(slider_id, (*raw, percent)));
    }
}

pub(super) fn set_core_mode(ui: &egui::Ui, core: bool) {
    ui.data_mut(|d| d.insert_temp(egui::Id::new("core-brightness-units"), core));
}
pub(super) fn core_mode(ui: &egui::Ui) -> bool {
    ui.data(|d| d.get_temp::<bool>(egui::Id::new("core-brightness-units")))
        .unwrap_or_default()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dragging_to_maximum_respects_the_selected_units() {
        for (core, expected) in [(false, 95), (true, 100)] {
            let ctx = egui::Context::default();
            let mut raw = 40;
            let mut pos = egui::Pos2::ZERO;
            for pressed in [None, Some(true), Some(false)] {
                let mut input = egui::RawInput::default();
                if let Some(pressed) = pressed {
                    input.events = vec![
                        egui::Event::PointerMoved(pos),
                        egui::Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers: Default::default(),
                        },
                    ];
                }
                let mut frame = ctx.run_ui(input, |ui| {
                    set_core_mode(ui, core);
                    let spacing = ui.spacing();
                    pos = ui.cursor().min
                        + egui::vec2(spacing.slider_width - 1., spacing.interact_size.y * 0.5);
                    base(ui, &mut raw);
                });
                frame.textures_delta.clear();
            }
            assert_eq!(raw, expected);
        }
    }

    #[test]
    fn opening_in_either_scale_never_rewrites_the_saved_request() {
        let ctx = egui::Context::default();
        for original in [0, 1, 41, 95, 96, 100] {
            let mut raw = original;
            for core in [false, true, false] {
                let mut output = ctx.run_ui(Default::default(), |ui| {
                    set_core_mode(ui, core);
                    base(ui, &mut raw);
                });
                output.textures_delta.clear();
                assert_eq!(raw, original);
            }
        }
        assert_eq!([0, 5, 40, 95, 100].map(gain), [0, 10, 45, 100, 71]);
    }
}
