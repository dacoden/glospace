// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
//! One full-width card per connected device. Text comes from the inventory. Art is
//! optional and chosen elsewhere, so an unknown model still gets a complete card.
use super::super::{artwork, theme};
use crate::backend::DeviceDescriptor;
use eframe::egui::{
    self, epaint::text::TextWrapping, pos2, vec2, Align2, Color32, FontId, Rect, Stroke, StrokeKind,
};

const HEIGHT: f32 = 132.;
const RADIUS: f32 = 10.;
const PAD: f32 = 14.;

/// Width given to the illustration. Text always keeps more than half the card.
fn art_width(card: f32, aspect: f32) -> f32 {
    ((HEIGHT - 4.) * aspect).min(card * 0.42)
}

fn title_case(kind: &str) -> String {
    let mut letters = kind.chars();
    letters
        .next()
        .map(|c| c.to_uppercase().chain(letters).collect())
        .unwrap_or_default()
}

pub(super) fn show(
    ui: &mut egui::Ui,
    device: &DeviceDescriptor,
    selected: bool,
    enabled: bool,
) -> egui::Response {
    let kind = title_case(&device.device_type);
    let detail = [kind.as_str(), device.layout.as_str()]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
    let usb = format!("{:04X}:{:04X}", device.vendor_id, device.product_id);
    let response = ui
        .add_enabled_ui(enabled, |ui| {
            let size = vec2(ui.available_width(), HEIGHT);
            let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
            response.widget_info(|| {
                egui::WidgetInfo::selected(
                    egui::WidgetType::Button,
                    enabled,
                    selected,
                    format!("{}, {detail}, {usb}", device.name),
                )
            });
            if ui.is_rect_visible(rect) {
                paint(ui, rect, &response, device, [&detail, &usb], selected);
            }
            response
        })
        .inner;
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn paint(
    ui: &egui::Ui,
    rect: Rect,
    response: &egui::Response,
    device: &DeviceDescriptor,
    [detail, usb]: [&str; 2],
    selected: bool,
) {
    let p = theme::palette(ui.visuals());
    let blue = ui.visuals().selection.bg_fill;
    let ring = ui.visuals().widgets.active.bg_stroke.color;
    let mut fill = p.surface;
    if selected {
        fill = fill.lerp_to_gamma(blue, 0.38);
    }
    if response.hovered() {
        fill = fill.lerp_to_gamma(p.outline, 0.22);
    }
    let edge = if response.has_focus() {
        Stroke::new(2., ring)
    } else if selected {
        Stroke::new(1.5, ring.lerp_to_gamma(blue, 0.35))
    } else if response.hovered() {
        Stroke::new(1., p.secondary)
    } else {
        Stroke::new(1., p.outline)
    };
    let painter = ui.painter();
    painter.rect_filled(rect, RADIUS, fill);
    hatch(
        &painter.with_clip_rect(rect.shrink(3.5).intersect(painter.clip_rect())),
        rect,
        if selected {
            fill.lerp_to_gamma(p.outline, 0.3)
        } else {
            p.hatch
        },
    );
    painter.rect_stroke(rect, RADIUS, edge, StrokeKind::Inside);

    let mut text_left = rect.left() + PAD + 4.;
    let dark = ui.visuals().dark_mode;
    let art = artwork::for_device(device).and_then(|art| Some((art, art.aspect(dark)?)));
    if let Some((art, aspect)) = art {
        let width = art_width(rect.width(), aspect);
        let scale = ui.ctx().pixels_per_point();
        let texels = (width * scale).round().max(1.);
        if let Some(texture) = art.texture(ui.ctx(), texels as usize, dark) {
            // Draw on whole pixels so the fine lines stay sharp.
            let snap = |v: f32| (v * scale).round() / scale;
            let size = texture.size_vec2() / scale;
            let min = pos2(
                snap(rect.left() + PAD * 0.5),
                snap(rect.center().y - size.y / 2.),
            );
            painter.image(
                texture.id(),
                Rect::from_min_size(min, size),
                Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)),
                Color32::WHITE,
            );
        }
        let x = rect.left() + PAD + width;
        painter.vline(
            x,
            rect.top() + PAD..=rect.bottom() - PAD,
            Stroke::new(1., if selected { edge.color } else { p.outline }),
        );
        text_left = x + PAD + 2.;
    }

    let text = ui.visuals().widgets.noninteractive.fg_stroke.color;
    let room = (rect.right() - PAD - text_left).max(40.);
    let row = |label: &str, font: FontId, color: Color32, rows: usize| {
        let mut job = egui::text::LayoutJob::single_section(
            label.to_owned(),
            egui::TextFormat::simple(font, color),
        );
        job.wrap = TextWrapping {
            max_width: room,
            max_rows: rows,
            ..Default::default()
        };
        painter.layout_job(job)
    };
    let rows = [
        row(&device.name, FontId::proportional(18.), text, 2),
        row(detail, FontId::proportional(14.), p.secondary, 1),
        row(usb, FontId::monospace(13.), p.secondary, 1),
    ];
    const GAP: f32 = 7.;
    let total = rows.iter().map(|g| g.size().y).sum::<f32>() + GAP * 2.;
    let mut y = rect.center().y - total / 2.;
    for galley in rows {
        let height = galley.size().y;
        painter.galley(pos2(text_left, y), galley, text);
        y += height + GAP;
    }
    // State is never carried by color alone.
    if selected && room > 210. {
        painter.text(
            rect.right_bottom() - vec2(PAD, PAD - 3.),
            Align2::RIGHT_BOTTOM,
            "Selected",
            FontId::proportional(12.),
            p.secondary,
        );
    }
}

/// Faint crossing diagonals across the card.
fn hatch(painter: &egui::Painter, rect: Rect, color: Color32) {
    const STEP: f32 = 13.;
    let stroke = Stroke::new(1., color);
    let (w, h) = (rect.width(), rect.height());
    for i in 0..((w + h) / STEP) as usize + 1 {
        let x = rect.left() + i as f32 * STEP;
        painter.line_segment([pos2(x - h, rect.bottom()), pos2(x, rect.top())], stroke);
        painter.line_segment([pos2(x - h, rect.top()), pos2(x, rect.bottom())], stroke);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(
        ctx: &egui::Context,
        width: f32,
        device: &DeviceDescriptor,
        selected: bool,
        events: Vec<egui::Event>,
    ) -> (Rect, bool, Vec<(String, Rect)>) {
        let mut seen = (Rect::NOTHING, false);
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(pos2(0., 0.), vec2(width, 300.))),
                events,
                ..Default::default()
            },
            |ui| {
                let r = show(ui, device, selected, true);
                seen = (r.rect, r.clicked());
            },
        );
        output.textures_delta.clear();
        let text = output
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::Shape::Text(t) => Some((
                    t.galley.text().to_owned(),
                    Rect::from_min_size(t.pos, t.galley.size()),
                )),
                _ => None,
            })
            .collect();
        (seen.0, seen.1, text)
    }

    #[test]
    fn card_fits_every_width_and_keeps_text_clear_of_the_art() {
        let ctx = egui::Context::default();
        let mut device = crate::app::simulation::descriptor();
        for width in [340., 456., 820., 1400.] {
            for selected in [false, true] {
                let (card, _, text) = frame(&ctx, width, &device, selected, vec![]);
                assert!(card.height() <= HEIGHT && card.width() <= width);
                let details: Vec<_> = text.iter().filter(|t| t.0 != "Selected").collect();
                assert_eq!(details.len(), 3);
                assert!(text.iter().any(|t| t.0 == "Keyboard · ISO"));
                assert!(text.iter().any(|t| t.0 == "342D:E3F0"));
                for (label, area) in &text {
                    assert!(card.expand(0.5).contains_rect(*area), "{width} {label}");
                }
                let art = art_width(card.width(), 960. / 568.);
                assert!(details.iter().all(|t| t.1.left() > card.left() + art));
            }
        }
        // A model without a drawing keeps the same card and starts at the left.
        device.product_id = 1;
        device.name = "Another keyboard".into();
        let (card, _, text) = frame(&ctx, 820., &device, false, vec![]);
        assert!(text.iter().all(|t| t.1.left() < card.left() + 40.));
    }

    #[test]
    fn whole_card_is_one_click_target() {
        let ctx = egui::Context::default();
        let device = crate::app::simulation::descriptor();
        let (card, ..) = frame(&ctx, 820., &device, false, vec![]);
        for at in [
            card.left_center() + vec2(60., 0.),
            card.right_center() - vec2(20., 0.),
        ] {
            let click = |pressed| egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            };
            frame(
                &ctx,
                820.,
                &device,
                false,
                vec![egui::Event::PointerMoved(at), click(true)],
            );
            assert!(frame(&ctx, 820., &device, false, vec![click(false)]).1);
        }
    }
}
