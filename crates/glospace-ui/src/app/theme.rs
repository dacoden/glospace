// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
//! Shared palette, frames and slider treatment. Presentation only: nothing here
//! can change a stored value, a capability or an operation plan.
use eframe::egui::{self, vec2, Color32, CornerRadius, Stroke, Visuals};

const fn rgb(hex: u32) -> Color32 {
    let [_, r, g, b] = hex.to_be_bytes();
    Color32::from_rgb(r, g, b)
}

/// Keyboard frame and keycap neutrals. The drawn board stays dark in every theme.
pub(crate) const BOARD: Color32 = rgb(0x0D1318);
const OUTLINE: Color32 = rgb(0x414956);

/// One accent per release stage. The pill beside the wordmark and every filled
/// slider track read it, so a new stage changes both by changing RELEASE.
/// Warnings, errors and unsaved edits have their own colors in Palette.
pub(super) struct Stage {
    /// None leaves out the pill and keeps the accent.
    label: Option<&'static str>,
    fill: Color32,
    line: Color32,
    text: Color32,
}

/// Purple. Blue is intended for beta. A stable accent has not been approved.
const ALPHA: Stage = Stage {
    label: Some("alpha"),
    fill: rgb(0x43205D),
    line: rgb(0xA66ACB),
    text: rgb(0xF7EAFF),
};

/// The active stage. A test keeps it in step with the package version.
pub(super) const RELEASE: Stage = ALPHA;

/// Colors with a role that egui's own visuals do not name.
#[derive(Clone, Copy)]
pub(crate) struct Palette {
    pub app: Color32,
    pub workspace: Color32,
    pub surface: Color32,
    pub outline: Color32,
    pub secondary: Color32,
    /// Amber for unsaved edits, readable as small text.
    pub attention: Color32,
    pub hatch: Color32,
}

pub(crate) fn palette(visuals: &Visuals) -> Palette {
    if visuals.dark_mode {
        Palette {
            app: rgb(0x0C1118),
            workspace: rgb(0x141925),
            surface: rgb(0x1D2532),
            outline: OUTLINE,
            secondary: rgb(0xAEB4BE),
            attention: rgb(0xF2B84B),
            hatch: rgb(0x252E3C),
        }
    } else {
        Palette {
            app: visuals.panel_fill,
            // egui's light faint color is additive, so name an opaque one here.
            workspace: rgb(0xFDFDFE),
            surface: rgb(0xF2F4F7),
            outline: rgb(0xB9BFC9),
            secondary: rgb(0x565D68),
            attention: rgb(0x9A5200),
            hatch: rgb(0xE1E5EB),
        }
    }
}

/// Installed for both egui themes so menus and windows match the workspace.
pub(super) fn install(ctx: &egui::Context, compact: bool) {
    ctx.all_styles_mut(|style| {
        style.spacing.item_spacing = vec2(9., if compact { 4. } else { 7. });
        style.spacing.button_padding = vec2(10., if compact { 3. } else { 6. });
        style.spacing.interact_size.y = if compact { 24. } else { 29. };
        for (name, size) in [
            (egui::TextStyle::Small, 12.),
            (egui::TextStyle::Body, 14.),
            (egui::TextStyle::Button, 14.),
        ] {
            style
                .text_styles
                .insert(name, egui::FontId::proportional(size));
        }
        if style.visuals.dark_mode {
            dark(&mut style.visuals);
        }
        // Pointing changes color only: no growing outline, corner or scroll bar.
        // The active state keeps its heavier line, which marks keyboard focus.
        let w = &mut style.visuals.widgets;
        w.hovered.corner_radius = w.inactive.corner_radius;
        w.hovered.fg_stroke.width = w.inactive.fg_stroke.width;
        w.hovered.expansion = w.inactive.expansion;
        style.spacing.scroll.floating_width = 6.;
        style.spacing.scroll.bar_width = 6.;
    });
}

fn dark(v: &mut Visuals) {
    let p = palette(v);
    v.panel_fill = p.app;
    v.window_fill = p.workspace;
    v.window_stroke = Stroke::new(1., p.outline);
    v.extreme_bg_color = BOARD;
    v.faint_bg_color = rgb(0x1A212D);
    v.weak_text_color = Some(p.secondary);
    v.warn_fg_color = p.attention;
    v.error_fg_color = rgb(0xFF8178);
    v.hyperlink_color = rgb(0x79B8F3);
    v.selection.bg_fill = rgb(0x24466C);
    v.selection.stroke.color = rgb(0xD3E8FC);

    let text = rgb(0xF0F0F5);
    let w = &mut v.widgets;
    w.noninteractive.bg_stroke.color = rgb(0x2C3441);
    w.noninteractive.fg_stroke.color = text;
    for (state, fill, line, ink) in [
        (&mut w.inactive, 0x1D2532, 0x323B49, 0xD6DAE2),
        (&mut w.hovered, 0x273142, 0x596577, 0xF0F0F5),
        // egui also uses the active state for keyboard focus.
        (&mut w.active, 0x2C394D, 0x7FB2E6, 0xFFFFFF),
        (&mut w.open, 0x1D2532, 0x596577, 0xF0F0F5),
    ] {
        state.weak_bg_fill = rgb(fill);
        state.bg_fill = rgb(fill);
        state.bg_stroke = Stroke::new(1., rgb(line));
        state.fg_stroke.color = rgb(ink);
        state.expansion = 0.;
    }
    // Checkboxes and unfilled slider rails need more separation than buttons.
    w.inactive.bg_fill = rgb(0x343D4B);
}

pub(super) fn workspace_frame(visuals: &Visuals) -> egui::Frame {
    let p = palette(visuals);
    egui::Frame::new()
        .fill(p.workspace)
        .stroke(Stroke::new(1., p.outline))
        .inner_margin(13)
        .corner_radius(10)
}

/// A tab, toggle or list entry. egui gives an unselected one a frame only while it
/// is hovered, yet always subtracts the outline from its padding, so with this
/// theme's outlines it would grow and push its neighbors. Here the frame is always
/// present and is transparent at rest.
pub(super) fn option<'a>(
    ui: &mut egui::Ui,
    selected: bool,
    label: impl egui::IntoAtoms<'a>,
) -> egui::Response {
    let saved = ui.style().clone();
    if !selected {
        let rest = &mut ui.visuals_mut().widgets.inactive;
        rest.weak_bg_fill = Color32::TRANSPARENT;
        rest.bg_stroke.color = Color32::TRANSPARENT;
    }
    let response = ui.add(egui::Button::new(label).selected(selected).frame(true));
    ui.set_style(saved);
    response
}

/// An option that stores its value when chosen.
pub(super) fn choice<'a, T: PartialEq>(
    ui: &mut egui::Ui,
    current: &mut T,
    value: T,
    label: impl egui::IntoAtoms<'a>,
) -> egui::Response {
    let mut response = option(ui, *current == value, label);
    if response.clicked() && *current != value {
        *current = value;
        response.mark_changed();
    }
    response
}

/// Same track and handle for every slider. The filled part takes the release
/// accent, the handle stays neutral. Navigation and selection stay blue.
pub(super) fn slider(ui: &mut egui::Ui, slider: egui::Slider<'_>) -> egui::Response {
    // Swap the style in place. A nested Ui would change wrapping and widget IDs.
    let saved = ui.style().clone();
    let v = ui.visuals_mut();
    v.slider_trailing_fill = true;
    v.selection.bg_fill = RELEASE.fill;
    v.handle_shape = egui::style::HandleShape::Rect { aspect_ratio: 0.45 };
    let (rail, ink) = (v.widgets.inactive.bg_fill, v.text_color());
    v.widgets.hovered.bg_fill = rail.lerp_to_gamma(ink, 0.22);
    v.widgets.active.bg_fill = rail.lerp_to_gamma(ink, 0.4);
    let response = ui.add(slider);
    ui.set_style(saved);
    response
}

/// Round typed text up to the next entry, like the report encoder and CLI.
fn typed(values: &[u8], text: &str) -> Option<usize> {
    let percent: f64 = text.trim().trim_end_matches('%').trim().parse().ok()?;
    percent.is_finite().then(|| {
        values
            .partition_point(|&v| f64::from(v) < percent)
            .min(values.len() - 1)
    })
}

/// Percentages the keyboard can represent. The slider walks positions in the
/// list, so pointer, arrow keys and typed text can never select another value.
/// Returns the chosen position only after an edit. `shown` may lie off the list.
pub(super) fn stepped(ui: &mut egui::Ui, shown: u8, values: &[u8], label: &str) -> Option<usize> {
    let last = values.len() - 1;
    let at = values.partition_point(|&v| v < shown).min(last);
    // An off-list value sits between two positions until the user edits it.
    let mut position = if values[at] == shown || at == 0 {
        at as f64
    } else {
        let (low, high) = (f64::from(values[at - 1]), f64::from(values[at]));
        at as f64 - (high - f64::from(shown)) / (high - low)
    };
    let list = values.to_vec();
    let widget = egui::Slider::new(&mut position, 0. ..=last as f64)
        .step_by(1.)
        .smart_aim(false)
        .clamping(egui::SliderClamping::Edits)
        .text(label)
        .custom_formatter(|n, _| {
            if n.fract() == 0. {
                values[(n as usize).min(last)].to_string()
            } else {
                shown.to_string()
            }
        })
        .custom_parser(move |text| typed(&list, text).map(|i| i as f64));
    slider(ui, widget)
        .changed()
        .then(|| position.round() as usize)
}

pub(super) fn stage_badge(ui: &mut egui::Ui) {
    let Some(stage) = RELEASE.label else { return };
    let text = ui.painter().layout_no_wrap(
        stage.to_owned(),
        egui::FontId::proportional(12.),
        RELEASE.text,
    );
    let size = text.size() + vec2(15., 4.);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::hover());
    ui.painter().rect(
        rect,
        CornerRadius::same((size.y / 2.) as u8),
        RELEASE.fill,
        Stroke::new(1., RELEASE.line),
        egui::StrokeKind::Inside,
    );
    ui.painter()
        .galley(rect.center() - text.size() / 2., text, RELEASE.text);
    if !glospace_core::MANUAL_CONFIGURATION {
        response.on_hover_text(glospace_core::OBSERVATION_ONLY);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_percentages_land_on_a_supported_step() {
        let gains = [0, 10, 15, 20, 85, 90, 95, 100];
        for (text, expected) in [
            ("0", 0),
            ("1", 10),
            ("5", 10),
            ("11 %", 15),
            ("86", 90),
            ("90%", 90),
            ("-4", 0),
            ("400", 100),
        ] {
            assert_eq!(
                typed(&gains, text).map(|i| gains[i]),
                Some(expected),
                "{text}"
            );
        }
        // Palettes and Surmount have no zero speed.
        assert_eq!(typed(&[5, 10, 15], "0"), Some(0));
        for text in ["", "fast", "NaN", "inf"] {
            assert_eq!(typed(&gains, text), None, "{text}");
        }
    }

    fn contrast(a: Color32, b: Color32) -> f32 {
        let l = |c| {
            let c = egui::Rgba::from(c);
            0.2126 * c.r() + 0.7152 * c.g() + 0.0722 * c.b() + 0.05
        };
        (l(a) / l(b)).max(l(b) / l(a))
    }

    #[test]
    fn stage_label_matches_a_prerelease_package() {
        let pre = env!("CARGO_PKG_VERSION_PRE");
        assert!(
            pre.is_empty() || RELEASE.label == pre.split('.').next(),
            "update RELEASE for {pre}"
        );
    }

    #[test]
    fn hovering_changes_no_outline_of_any_control() {
        use eframe::egui::{pos2, Event, RawInput, Rect, Shape};
        for theme in [egui::Theme::Dark, egui::Theme::Light] {
            let ctx = egui::Context::default();
            install(&ctx, false);
            ctx.set_theme(theme);
            let frame = |at: Option<egui::Pos2>| {
                let mut controls = Vec::new();
                let input = RawInput {
                    screen_rect: Some(Rect::from_min_size(pos2(0., 0.), vec2(900., 200.))),
                    events: vec![at.map_or(Event::PointerGone, Event::PointerMoved)],
                    ..Default::default()
                };
                let mut output = ctx.run_ui(input, |ui| {
                    ui.horizontal(|ui| {
                        let mut value = 40.;
                        controls = vec![
                            option(ui, false, "Off").rect,
                            option(ui, true, "On").rect,
                            ui.button("Button").rect,
                            ui.checkbox(&mut true, "Check").rect,
                            slider(ui, egui::Slider::new(&mut value, 0. ..=100.)).rect,
                            egui::ComboBox::from_id_salt("list")
                                .selected_text("List")
                                .show_ui(ui, |_| {})
                                .response
                                .rect,
                        ];
                    });
                });
                output.textures_delta.clear();
                let painted: Vec<_> = output
                    .shapes
                    .iter()
                    .filter_map(|s| match &s.shape {
                        Shape::Rect(r) => Some((r.rect, r.corner_radius)),
                        _ => None,
                    })
                    .collect();
                (controls, painted)
            };
            frame(None);
            let rest = frame(None);
            for control in rest.0.clone() {
                for _ in 0..2 {
                    frame(Some(control.center()));
                }
                assert_eq!(frame(Some(control.center())), rest, "{theme:?} {control:?}");
            }
        }
    }

    #[test]
    fn slider_fill_is_the_pill_color_and_the_handle_stays_distinct() {
        for theme in [egui::Theme::Dark, egui::Theme::Light] {
            let ctx = egui::Context::default();
            install(&ctx, false);
            ctx.set_theme(theme);
            let mut value = 50.;
            let mut output = ctx.run_ui(Default::default(), |ui| {
                let before = ui.style().clone();
                stage_badge(ui);
                slider(ui, egui::Slider::new(&mut value, 0. ..=100.));
                assert_eq!(*ui.style(), before, "the accent must not leak");
            });
            output.textures_delta.clear();
            let rects: Vec<_> = output
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    egui::Shape::Rect(r) => Some(r),
                    _ => None,
                })
                .collect();
            // The pill and the filled track, both exactly this color.
            let accented = rects.iter().filter(|r| r.fill == RELEASE.fill).count();
            assert_eq!(accented, 2, "{theme:?}");
            // The light or dark handle edge marks the value on either side of it.
            let v = &ctx.style_of(theme).visuals;
            for state in [&v.widgets.inactive, &v.widgets.hovered, &v.widgets.active] {
                let edge = state.fg_stroke.color;
                assert!(
                    contrast(edge, v.widgets.inactive.bg_fill) >= 3.,
                    "{theme:?}"
                );
            }
        }
    }

    #[test]
    fn dark_text_and_controls_keep_readable_contrast() {
        let ctx = egui::Context::default();
        install(&ctx, false);
        let style = ctx.style_of(egui::Theme::Dark);
        let v = &style.visuals;
        let p = palette(v);
        for ground in [p.app, p.workspace, p.surface] {
            for text in [
                v.widgets.noninteractive.fg_stroke.color,
                p.secondary,
                v.warn_fg_color,
                v.error_fg_color,
            ] {
                assert!(contrast(text, ground) >= 4.5, "{text:?} on {ground:?}");
            }
        }
        for w in [&v.widgets.inactive, &v.widgets.hovered, &v.widgets.active] {
            assert!(contrast(w.fg_stroke.color, w.weak_bg_fill) >= 4.5);
        }
        assert!(contrast(v.selection.stroke.color, v.selection.bg_fill) >= 4.5);
        assert!(contrast(RELEASE.text, RELEASE.fill) >= 4.5);
        assert!(contrast(v.widgets.active.bg_stroke.color, p.workspace) >= 3.);
        let light = ctx.style_of(egui::Theme::Light);
        let p = palette(&light.visuals);
        for ground in [p.workspace, p.surface] {
            assert!(contrast(p.secondary, ground) >= 4.5);
            assert!(contrast(p.attention, ground) >= 4.5);
        }
        assert!(!light.visuals.dark_mode && light.visuals.panel_fill != p.outline);
    }
}
