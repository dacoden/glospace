// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
//! Offer only brightness and speed values the keyboard can represent. Config,
//! preset and operation fields stay in CORE units. Opening a page, switching
//! units or editing another field never rewrites a stored request.
use super::theme;
use crate::model::BaseBrightness;
use eframe::egui;

/// CORE requests and speeds share ceiling steps of five on the wire.
const FIVES: [u8; 21] = {
    let mut v = [0; 21];
    let mut i = 0;
    while i < v.len() {
        v[i] = i as u8 * 5;
        i += 1;
    }
    v
};

pub(super) fn gain(raw: u8) -> u8 {
    BaseBrightness::from_core(raw).map_or(0, BaseBrightness::gain)
}

/// Requests in one step produce the same report.
pub(super) fn same_step(a: u8, b: u8) -> bool {
    a <= 100 && b <= 100 && a.div_ceil(5) == b.div_ceil(5)
}

fn edit(ui: &mut egui::Ui, raw: &mut u8, shown: u8, values: &[u8], label: &str) -> Option<usize> {
    if *raw > 100 {
        ui.label(format!("Invalid {}", label.to_lowercase()));
        return None;
    }
    theme::stepped(ui, shown, values, label)
}

pub(super) fn side(ui: &mut egui::Ui, raw: &mut u8) {
    let shown = raw.div_ceil(5) * 5;
    if let Some(step) = edit(ui, raw, shown, &FIVES, "Side brightness % (CORE)") {
        *raw = FIVES[step];
    }
}

/// Base gain has twenty regular levels: 0, then 10–100 in fives. There is no 5%
/// level. CORE units expose its twenty-one requests, including the dimmer 100%.
pub(super) fn base(ui: &mut egui::Ui, raw: &mut u8) {
    let core = core_mode(ui);
    let gains: [u8; 20] = std::array::from_fn(|level| gain(FIVES[level]));
    let (shown, values, label) = if core {
        (raw.div_ceil(5) * 5, &FIVES[..], "CORE %")
    } else {
        (gain(*raw), &gains[..], "Brightness %")
    };
    // Level index and CORE step coincide in both lists.
    if let Some(level) = edit(ui, raw, shown, values, label) {
        *raw = FIVES[level];
    }
}

/// `minimum` is 5 for the built-in palettes and Surmount, 0 for the others.
pub(super) fn speed(ui: &mut egui::Ui, raw: &mut u8, minimum: u8) {
    let values = &FIVES[usize::from(minimum.div_ceil(5))..];
    let shown = raw.div_ceil(5) * 5;
    if let Some(step) = edit(ui, raw, shown, values, "Speed %") {
        *raw = values[step];
    }
}

/// Speed zero is invalid for palettes. Enter at their slowest supported step.
pub(super) fn palette_speed(raw: u8) -> u8 {
    if raw == 0 {
        5
    } else {
        raw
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
