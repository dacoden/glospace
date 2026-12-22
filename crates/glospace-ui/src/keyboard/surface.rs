// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
//! Shared unit-space drawing and picking. No device or configuration access.
use super::{rows, KeyDef, KeyboardLayout};
use eframe::egui::{self, pos2, vec2, Color32, Rect, Stroke, StrokeKind, Ui};
use std::{collections::BTreeSet, sync::OnceLock};

pub type Keys = BTreeSet<String>;
pub type Strip = [[u8; 3]; 6];
pub const DARK: Color32 = Color32::from_rgb(44, 49, 60);
const PURPLE: Color32 = Color32::from_rgb(191, 152, 255);
const LIGHT_INK: Color32 = Color32::from_rgb(236, 239, 245);

/// Lit keys keep black lettering in every hue. The strongest channel decides, so a
/// blue row and a yellow row at full level agree and a color cycle does not flicker
/// between inks. Half-lit reds and blues are nearly black, so they switch later.
fn takes_black(fill: Color32) -> bool {
    let level = fill.r().max(fill.g()).max(fill.b());
    level >= 190 || (level >= 140 && luminance(fill.into()) >= 0.085)
}

fn luminance(c: egui::Rgba) -> f32 {
    0.2126 * c.r() + 0.7152 * c.g() + 0.0722 * c.b()
}

/// Deep blue and violet are vivid but too dark for black ink. Raise just the drawn
/// cap to a readable luminance, keeping its hue. Stored colors, the swatch and the
/// light strips are unaffected.
fn readable(fill: Color32, amount: f32) -> Color32 {
    const FLOOR: f32 = 0.135;
    let color = egui::Rgba::from(fill);
    let missing = FLOOR - luminance(color);
    if missing <= 0. || amount <= 0. {
        return fill;
    }
    // Mixing with white in linear light raises luminance by t * (1 - luminance).
    let t = missing / (1. - luminance(color)) * amount;
    Color32::from(color * (1. - t) + egui::Rgba::WHITE * t)
}

/// Ink for keycap text and icons. Every mark is drawn through here so letters
/// and arrows cannot drift apart.
struct Ink<'a> {
    painter: &'a egui::Painter,
    color: Color32,
}
impl Ink<'_> {
    fn line(&self, segment: [egui::Pos2; 2], width: f32) {
        self.painter
            .line_segment(segment, Stroke::new(width, self.color));
    }
    fn arrow(&self, from: egui::Pos2, dir: egui::Vec2, width: f32) {
        self.painter
            .arrow(from, dir, Stroke::new(width, self.color));
    }
    fn text(&self, pos: egui::Pos2, label: &str, size: f32) {
        self.painter.text(
            pos,
            egui::Align2::LEFT_TOP,
            label,
            egui::FontId::proportional(size),
            self.color,
        );
    }
}

struct Cap {
    def: &'static KeyDef,
    top: Rect,
    foot: Option<Rect>,
    contour: Option<Box<[egui::Pos2]>>,
}
impl Cap {
    /// The logo badge has a light and a lighting address, but it is a flat plate in
    /// the case. It reaches further back than a keycap would.
    fn plate(&self) -> Option<Rect> {
        (self.def.logical_id == "Badge").then(|| {
            let mut plate = self.top.expand(0.02);
            plate.min.y = -0.34;
            plate
        })
    }
    fn hit(&self, p: egui::Pos2) -> bool {
        let Some(points) = &self.contour else {
            return self.plate().unwrap_or(self.top).contains(p);
        };
        let mut inside = false;
        let mut a = points[points.len() - 1];
        for &b in points {
            if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (b.x - a.x) * (p.y - a.y) / (b.y - a.y) {
                inside = !inside;
            }
            a = b;
        }
        inside
    }
}
// One clockwise path in key units, including the concave step by the ISO key.
// A point on the join inside the stem can see every edge of this polygon.
fn enter_outline(top: Rect, stem: Rect) -> Box<[egui::Pos2]> {
    let corners = [
        top.left_top(),
        top.right_top(),
        stem.right_bottom(),
        stem.left_bottom(),
        stem.left_top(),
        top.left_bottom(),
    ];
    let mut points = Vec::with_capacity(30);
    for (i, &corner) in corners.iter().enumerate() {
        let from = corner + (corners[(i + 5) % 6] - corner).normalized() * 0.09;
        let to = corner + (corners[(i + 1) % 6] - corner).normalized() * 0.09;
        for step in 0..=4 {
            let t = step as f32 / 4.;
            points.push(from.lerp(corner, t).lerp(corner.lerp(to, t), t));
        }
    }
    points.into_boxed_slice()
}

fn legend(def: &KeyDef, u: f32) -> &'static str {
    match def.logical_id {
        "PageUp" if u < 38. => "PU",
        "PageDown" if u < 38. => "PD",
        "ShiftLeft" | "ShiftRight" if u < 35. => "Sh",
        "ControlLeft" if u < 33. => "Ctl",
        "MetaLeft" if u < 35. => "OS",
        "AltRight" if u < 35. => "Alt",
        _ => def.label,
    }
}

/// Badge light on its dark plate. An unlit emblem stays visible in gray.
fn emblem(fill: Color32) -> Color32 {
    let level = f32::from(fill.r().max(fill.g()).max(fill.b())) / 255.;
    let lift = (84. * (1. - level)).round() as u8;
    let [r, g, b, _] = fill.to_array();
    readable(
        Color32::from_rgb(
            r.saturating_add(lift),
            g.saturating_add(lift),
            b.saturating_add(lift),
        ),
        1.,
    )
}

/// A plate level with the case: no cap edge, no shadow, no legend. It carries a
/// simplified wave mark and a small indicator, both in the badge light.
fn badge(painter: &egui::Painter, plate: Rect, u: f32, fill: Color32, selected: bool) {
    let light = emblem(fill);
    let edge = if selected {
        Stroke::new(2.5, PURPLE)
    } else {
        Stroke::new(1., Color32::from_gray(74))
    };
    let base = Color32::from_rgb(27, 31, 39).lerp_to_gamma(fill, 0.16);
    painter.rect(plate, 1.5, base, edge, StrokeKind::Inside);
    let at = |x: f32, y: f32| plate.center_top() + vec2(x, y) * u;
    for (y, half) in [(0.27, 0.17), (0.41, 0.25), (0.55, 0.17)] {
        let wave = (0..=12)
            .map(|i| {
                let t = i as f32 / 6. - 1.;
                at(t * half, y - 0.065 * (t * 2.6).sin() - 0.03 * t)
            })
            .collect();
        painter.add(egui::Shape::line(
            wave,
            Stroke::new((u * 0.055).max(1.2), light),
        ));
    }
    let indicator = Rect::from_center_size(at(0., 0.93), vec2(0.42, 0.13) * u);
    painter.rect_filled(indicator, u * 0.065, light);
}

fn geometry(layout: KeyboardLayout) -> &'static [Cap] {
    static ISO: OnceLock<Vec<Cap>> = OnceLock::new();
    static ANSI: OnceLock<Vec<Cap>> = OnceLock::new();
    let iso = layout == KeyboardLayout::Iso;
    (if iso { &ISO } else { &ANSI }).get_or_init(|| {
        let mut caps = Vec::with_capacity(82);
        for (r, row) in rows(layout).iter().enumerate() {
            let y = if r == 0 { 0. } else { r as f32 + 0.30 };
            let mut x = 0.;
            for k in *row {
                match k.logical_id {
                    "F1" | "F5" | "F9" => x += 0.25,
                    "Badge" => x = 14.,
                    "Delete" | "PageUp" | "PageDown" | "End" => x = 15.2,
                    "ArrowUp" => x = 14.2,
                    "ArrowLeft" => x = 13.2,
                    _ => {}
                }
                let width = match k.logical_id {
                    "Enter" if iso => 1.5,
                    "ShiftLeft" if iso => 1.25,
                    "ShiftRight" => 1.75,
                    _ => k.width,
                };
                let mut top = Rect::from_min_size(pos2(x, y), vec2(width, 1.)).shrink(0.04);
                let foot = if iso && k.logical_id == "Enter" {
                    top.max.y = y + 0.96;
                    Some(Rect::from_min_max(
                        pos2(13.79, top.bottom()),
                        pos2(14.96, y + 1.96),
                    ))
                } else {
                    None
                };
                caps.push(Cap {
                    def: k,
                    top,
                    foot,
                    contour: foot.map(|r| enter_outline(top, r)),
                });
                x += width;
            }
        }
        debug_assert!(
            caps.iter()
                .map(|k| k.def.physical_id)
                .collect::<BTreeSet<_>>()
                .len()
                == caps.len()
        );
        caps
    })
}

#[derive(Default, Clone)]
struct Groups(Vec<Keys>);
impl Groups {
    // A group is learned by an edit, never by merely selecting keys.
    // The last edited group retires any groups it intersects.
    fn remember(&mut self, keys: &Keys) {
        if keys.len() > 1 {
            self.0.retain(|group| group.is_disjoint(keys));
            self.0.push(keys.clone());
        }
    }
    fn select(&self, keys: &mut Keys, hit: Option<&str>, ctrl: bool) {
        let Some(id) = hit else {
            keys.clear();
            return;
        };
        if ctrl {
            if !keys.remove(id) {
                keys.insert(id.to_owned());
            }
        } else if let Some(group) = self.0.iter().find(|g| g.contains(id)) {
            keys.clone_from(group);
        } else {
            keys.clear();
            keys.insert(id.into());
        }
    }
}

pub struct Board {
    pub response: egui::Response,
    layout: KeyboardLayout,
    unit: f32,
    origin: egui::Pos2,
    drag: Option<Rect>,
    group_id: egui::Id,
}
impl Board {
    pub fn width(ui: &Ui) -> f32 {
        ui.available_width().min(
            17.2 * ui
                .input(|i| i.content_rect().height() / 15.)
                .clamp(35., 56.),
        )
    }

    pub fn new(ui: &mut Ui, layout: KeyboardLayout) -> Self {
        let unit = Self::width(ui) / 17.2;
        let (id, area) = ui.allocate_space(vec2(ui.available_width(), unit * 7.3));
        let body = Rect::from_center_size(area.center(), vec2(unit * 17.2, unit * 7.3));
        #[cfg(test)]
        ui.data_mut(|d| d.insert_temp(egui::Id::new("keyboard-fit"), (area, body)));
        let response = ui.interact(body, id, egui::Sense::click_and_drag());
        Self {
            response,
            layout,
            unit,
            origin: body.min + vec2(unit * 0.5, unit * 0.5),
            drag: None,
            group_id: ui.make_persistent_id(("groups", layout.label())),
        }
    }
    fn rect(&self, r: Rect) -> Rect {
        Rect::from_min_max(
            self.origin + r.min.to_vec2() * self.unit,
            self.origin + r.max.to_vec2() * self.unit,
        )
    }
    pub fn pointer_unit(&self) -> Option<egui::Vec2> {
        if !self.response.clicked() {
            return None;
        }
        let p = (self.response.interact_pointer_pos()? - self.origin) / self.unit;
        geometry(self.layout)
            .iter()
            .find(|c| c.def.logical_id != "Badge" && c.hit(p.to_pos2()))
            .map(|c| c.top.center().to_vec2())
    }
    fn groups(&self) -> egui::Id {
        self.group_id
    }
    pub fn remember(&self, ui: &Ui, selected: &Keys) {
        ui.data_mut(|d| {
            d.get_temp_mut_or_default::<Groups>(self.groups())
                .remember(selected)
        });
    }
    pub fn interact(&mut self, ui: &Ui, selected: &mut Keys, badge: bool) {
        if !self.response.enabled() {
            return;
        }
        let ctrl = ui.input(|i| i.modifiers.ctrl);
        let caps = || {
            geometry(self.layout)
                .iter()
                .filter(|c| badge || c.def.logical_id != "Badge")
        };
        if self.response.clicked() {
            let hit = self.response.interact_pointer_pos().and_then(|p| {
                let pt = ((p - self.origin) / self.unit).to_pos2();
                caps().find(|c| c.hit(pt)).map(|c| c.def.logical_id)
            });
            ui.data_mut(|d| {
                d.get_temp_mut_or_default::<Groups>(self.groups())
                    .select(selected, hit, ctrl)
            });
        } else if self.response.dragged() || self.response.drag_stopped() {
            let drag_id = self.response.id.with("anchor");
            if self.response.drag_started() {
                if let Some(p) = ui.input(|i| i.pointer.press_origin()) {
                    ui.data_mut(|d| d.insert_temp(drag_id, p));
                }
            }
            let start = ui.data(|d| d.get_temp::<egui::Pos2>(drag_id));
            if let Some((a, b)) = start.zip(ui.input(|i| i.pointer.interact_pos())) {
                let area = Rect::from_two_pos(a, b).intersect(self.response.rect);
                self.drag = Some(area);
                if self.response.drag_stopped() {
                    ui.data_mut(|d| d.remove::<egui::Pos2>(drag_id));
                    if !ctrl {
                        selected.clear();
                    }
                    for cap in caps().filter(|c| {
                        area.intersects(self.rect(c.top))
                            || c.foot.is_some_and(|r| area.intersects(self.rect(r)))
                    }) {
                        selected.insert(cap.def.logical_id.to_owned());
                    }
                }
            }
        } else if ui.input(|i| i.pointer.primary_clicked())
            && ui.ctx().interaction_snapshot(|s| s.clicked.is_none())
        {
            selected.clear();
        }
    }
    pub fn toolbar(&self, ui: &mut Ui, keys: &mut Keys) {
        ui.horizontal_wrapped(|ui| {
            if ui.button("Select all").clicked() {
                *keys = geometry(self.layout)
                    .iter()
                    .filter(|c| c.def.logical_id != "Badge")
                    .map(|c| c.def.logical_id.to_owned())
                    .collect();
            }
            if !keys.is_empty() && ui.button("Deselect").clicked() {
                keys.clear();
            }
        });
    }

    pub fn paint(
        &self,
        ui: &Ui,
        keys: &Keys,
        strips: Option<[Strip; 2]>,
        mut color: impl FnMut(&KeyDef, egui::Pos2) -> (Color32, bool),
    ) {
        if !ui.is_rect_visible(self.response.rect) {
            return;
        }
        let painter = ui.painter_at(self.response.rect);
        let u = self.unit;
        painter.rect(
            self.response.rect,
            10.,
            crate::app::BOARD,
            Stroke::new(1., Color32::from_rgb(65, 73, 86)),
            StrokeKind::Inside,
        );
        for (s, x) in [-0.32, 16.41].into_iter().enumerate() {
            for row in 0..6 {
                let rgb = strips.map_or([57, 65, 78], |p| p[s][row]);
                painter.rect_filled(
                    self.rect(Rect::from_min_size(
                        pos2(x, 0.12 + row as f32 * 1.01),
                        vec2(0.11, 1.02),
                    )),
                    2.,
                    Color32::from_rgb(rgb[0], rgb[1], rgb[2]),
                );
            }
        }
        let center = self.origin + vec2(15.70, 0.5) * u;
        painter.circle(
            center,
            u * 0.47,
            DARK,
            Stroke::new(2., Color32::from_gray(106)),
        );
        painter.circle_filled(center, u * 0.36, Color32::from_gray(30));
        for cap in geometry(self.layout) {
            let def = cap.def;
            let (fill, mark) = color(def, cap.top.center());
            let selected = keys.contains(def.logical_id);
            if let Some(plate) = cap.plate() {
                let plate = self.rect(plate);
                badge(&painter, plate, u, fill, selected);
                let corner = plate.right_bottom() - vec2(6., 7.);
                if selected {
                    painter.circle_filled(corner, 4., Color32::BLACK);
                    painter.circle_filled(corner, 3., PURPLE);
                } else if mark {
                    painter.circle_filled(corner, 2., LIGHT_INK);
                }
                continue;
            }
            let top = self.rect(cap.top);
            let foot = cap.foot.map(|r| self.rect(r));
            // Fade briefly when a cap crosses between lit and unlit. A settled
            // color always has fully black or fully light lettering.
            let shade = ui.ctx().animate_bool_with_time(
                self.response.id.with(def.logical_id),
                takes_black(fill),
                0.12,
            );
            let fill = readable(fill, shade);
            let ink = Ink {
                painter: &painter,
                color: LIGHT_INK.lerp_to_gamma(Color32::BLACK, shade),
            };
            let edge = if selected {
                Stroke::new(2.5, PURPLE)
            } else {
                Stroke::new(1., Color32::from_white_alpha(39))
            };
            if let (Some(contour), Some(stem)) = (&cap.contour, foot) {
                let outline: Vec<_> = contour
                    .iter()
                    .map(|p| self.origin + p.to_vec2() * u)
                    .collect();
                let mut mesh = egui::Mesh::default();
                mesh.colored_vertex(stem.center_top(), fill);
                for (i, &p) in outline.iter().enumerate() {
                    mesh.colored_vertex(p, fill);
                    mesh.add_triangle(0, i as u32 + 1, ((i + 1) % outline.len()) as u32 + 1);
                }
                painter.add(mesh);
                painter.add(egui::Shape::closed_line(outline, edge));
            } else {
                painter.rect(top, 4., fill, edge, StrokeKind::Inside);
            }
            let bottom = foot.unwrap_or(top);
            painter.line_segment(
                [
                    bottom.left_bottom() + vec2(4., -2.),
                    bottom.right_bottom() + vec2(-4., -2.),
                ],
                Stroke::new(2., Color32::from_black_alpha(47)),
            );
            let label = legend(def, u);
            let size = (u * 0.32)
                .clamp(9., 14.)
                .min((top.width() - 5.) / (label.chars().count() as f32 * 0.62));
            let arrow = match def.logical_id {
                "ArrowUp" => Some(vec2(0., -1.)),
                "ArrowDown" => Some(vec2(0., 1.)),
                "ArrowLeft" => Some(vec2(-1., 0.)),
                "ArrowRight" => Some(vec2(1., 0.)),
                _ => None,
            };
            if let Some(dir) = arrow {
                ink.arrow(top.center() - dir * u * 0.19, dir * u * 0.38, 1.7);
            } else if matches!(def.logical_id, "Backspace" | "Tab") {
                let tab = def.logical_id == "Tab";
                let y = top.center().y;
                let x = top.center().x;
                let start = if tab { x - 0.32 * u } else { x + 0.38 * u };
                let end = if tab { x + 0.26 * u } else { x - 0.38 * u };
                ink.arrow(pos2(start, y), vec2(end - start, 0.), 1.6);
                if tab {
                    let x = end + 0.05 * u;
                    ink.line([pos2(x, y - 0.17 * u), pos2(x, y + 0.17 * u)], 1.6);
                }
            } else {
                ink.text(top.min + vec2(0.10 * u, 0.08 * u), label, size);
            }
            if selected {
                painter.circle_filled(top.right_bottom() - vec2(7., 8.), 4., Color32::BLACK);
                painter.circle_filled(top.right_bottom() - vec2(7., 8.), 3., PURPLE);
            } else if mark {
                painter.circle_filled(top.right_bottom() - vec2(6., 7.), 2., ink.color);
            }
        }
        if let Some(area) = self.drag {
            painter.rect(
                area,
                2.,
                Color32::from_rgba_unmultiplied(171, 133, 249, 50),
                Stroke::new(1., PURPLE),
                StrokeKind::Inside,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn legends_are_black_on_every_lit_hue_and_light_on_dim_keys() {
        let contrast = |a: Color32, b: Color32| {
            let (a, b) = (luminance(a.into()) + 0.05, luminance(b.into()) + 0.05);
            (a / b).max(b / a)
        };
        for hue in 0..360 {
            for value in [0.6, 0.8, 1.] {
                let lit: Color32 = egui::ecolor::Hsva::new(hue as f32 / 360., 1., value, 1.).into();
                assert!(takes_black(lit) || value < 0.8, "every vivid hue is black");
                if takes_black(lit) {
                    assert!(
                        contrast(readable(lit, 1.), Color32::BLACK) >= 3.6,
                        "{lit:?}"
                    );
                } else {
                    assert!(contrast(lit, LIGHT_INK) >= 3., "{lit:?}");
                }
            }
        }
        for dark in [DARK, Color32::BLACK, Color32::from_rgb(90, 0, 20)] {
            assert!(!takes_black(dark) && contrast(dark, LIGHT_INK) >= 7.);
        }
        // Colors that already carry black ink are drawn exactly as chosen.
        for vivid in [Color32::RED, Color32::GREEN, Color32::from_rgb(0, 152, 230)] {
            assert_eq!(readable(vivid, 1.), vivid);
        }
    }

    #[test]
    fn iso_return_and_switches_are_single_distinct_targets() {
        let keys = geometry(KeyboardLayout::Iso);
        assert_eq!(keys.len(), 82);
        let hit = |x, y| {
            keys.iter()
                .filter(|k| k.hit(pos2(x, y)))
                .map(|k| k.def.logical_id)
                .collect::<Vec<_>>()
        };
        assert_eq!(hit(13.6, 2.7), ["Enter"]);
        assert_eq!(hit(14.1, 3.8), ["Enter"]);
        assert_eq!(hit(13.6, 3.8), ["Hashtag"]);
        assert_eq!(hit(1.6, 4.7), ["BackslashLeft"]);
        // The whole visible plate selects the badge light and touches no key.
        for y in [-0.3, 0.1, 0.5, 0.95] {
            assert_eq!(hit(14.5, y), ["Badge"]);
        }
        let plate = keys.iter().find_map(Cap::plate).unwrap();
        assert!(keys
            .iter()
            .filter(|k| k.plate().is_none())
            .all(|k| !k.top.intersects(plate)));
        assert_eq!(keys.iter().filter(|k| k.plate().is_some()).count(), 1);
        assert!(hit(15.7, 0.5).is_empty());
        for k in keys {
            let p = k.top.center();
            assert_eq!(hit(p.x, p.y), [k.def.logical_id]);
            assert!(k.top.right() <= 16.2);
        }
    }
    #[test]
    fn continuous_return_and_aligned_navigation_preserve_layout_identities() {
        for layout in [KeyboardLayout::Iso, KeyboardLayout::Ansi] {
            let cap = |id: &str| {
                geometry(layout)
                    .iter()
                    .find(|c| c.def.logical_id == id)
                    .unwrap()
            };
            let x = |id| cap(id).top.center().x;
            for name in ["Delete", "PageUp", "PageDown", "End"] {
                assert!((x("ArrowRight") - x(name)).abs() < 0.001);
            }
            assert!((x("ArrowUp") - x("ArrowDown")).abs() < 0.001);
            assert!(cap("ArrowLeft").top.left() > cap("Fn").top.right());
            let enter = cap("Enter");
            if layout == KeyboardLayout::Iso {
                assert_eq!(enter.def.physical_id, 80);
                assert!(enter.contour.is_some());
                for y in [3.21, 3.26, 3.31] {
                    assert!(enter.hit(pos2(14., y)));
                }
                assert!(!enter.hit(pos2(13.60, 3.31)));
                assert_eq!(legend(cap("Hashtag").def, 40.), "#");
                assert_eq!(legend(cap("BackslashLeft").def, 40.), r"\");
            } else {
                assert_eq!(enter.def.physical_id, 81);
                assert!(enter.contour.is_none());
                assert_eq!(legend(cap("Backslash").def, 40.), r"\");
            }
        }
    }
    #[test]
    fn edited_groups_have_exclusive_membership_and_ctrl_never_expands() {
        let mut g = Groups::default();
        let mut keys = Keys::new();
        for name in ["KeyW", "KeyA", "KeyS", "KeyD"] {
            g.select(&mut keys, Some(name), true);
        }
        g.remember(&keys);
        g.select(&mut keys, None, false);
        assert!(keys.is_empty());
        g.select(&mut keys, Some("KeyW"), false);
        assert_eq!(keys.len(), 4);
        g.select(&mut keys, Some("KeyW"), true);
        assert_eq!(keys.len(), 3);
        g.remember(&keys);
        g.select(&mut keys, Some("KeyW"), false);
        assert_eq!(keys.len(), 1);
        g.select(&mut keys, Some("KeyS"), true);
        assert_eq!(keys.len(), 2);
        g.select(&mut keys, Some("KeyA"), false);
        assert_eq!(keys.len(), 3);
    }
    #[test]
    fn hovering_retains_only_the_printed_legend() {
        let ctx = egui::Context::default();
        for n in 0..6 {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    time: Some(n as f64),
                    events: vec![egui::Event::PointerMoved(pos2(126., 56.))],
                    screen_rect: Some(Rect::from_min_size(
                        egui::Pos2::ZERO,
                        vec2(56. * 17.2, 1050.),
                    )),
                    ..Default::default()
                },
                |ui| {
                    Board::new(ui, KeyboardLayout::Iso)
                        .paint(ui, &Keys::new(), None, |_, _| (DARK, false));
                },
            );
            out.textures_delta.clear();
            assert_eq!(
                out.shapes
                    .iter()
                    .filter(|s| matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()=="F1"))
                    .count(),
                1
            );
        }
    }

    #[test]
    fn badge_light_is_selectable_only_where_it_can_be_edited() {
        for (editable, expected) in [(true, vec!["Badge"]), (false, vec![])] {
            // Both ends of the plate, beyond the area of a keycap.
            for y in [-0.3, 0.95] {
                let ctx = egui::Context::default();
                let mut keys = Keys::new();
                for pressed in [None, Some(true), Some(false)] {
                    let pos = pos2(15. * 56., (y + 0.5) * 56.);
                    let mut events = vec![egui::Event::PointerMoved(pos)];
                    events.extend(pressed.map(|pressed| egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: Default::default(),
                    }));
                    let input = egui::RawInput {
                        events,
                        screen_rect: Some(Rect::from_min_size(
                            egui::Pos2::ZERO,
                            vec2(56. * 17.2, 1050.),
                        )),
                        ..Default::default()
                    };
                    let mut output = ctx.run_ui(input, |ui| {
                        Board::new(ui, KeyboardLayout::Iso).interact(ui, &mut keys, editable);
                    });
                    output.textures_delta.clear();
                }
                assert!(keys.iter().eq(expected.iter()), "{editable} {y} {keys:?}");
            }
        }
    }

    #[test]
    fn pointer_selection_and_area_release() {
        let ctx = egui::Context::default();
        let mut keys = Keys::new();
        let mut frame = |x: f32, y: f32, ctrl: bool, press: Option<bool>| {
            let modifiers = egui::Modifiers {
                ctrl,
                ..Default::default()
            };
            let pos = pos2((x + 0.5) * 56., (y + 0.5) * 56.);
            let mut events = vec![
                egui::Event::ModifiersChanged(modifiers),
                egui::Event::PointerMoved(pos),
            ];
            if let Some(pressed) = press {
                events.push(egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers,
                });
            }
            let mut output = ctx.run_ui(
                egui::RawInput {
                    events,
                    screen_rect: Some(Rect::from_min_size(
                        egui::Pos2::ZERO,
                        vec2(56. * 17.2, 1050.),
                    )),
                    ..Default::default()
                },
                |ui| {
                    Board::new(ui, KeyboardLayout::Iso).interact(ui, &mut keys, false);
                },
            );
            output.textures_delta.clear();
            keys.len()
        };
        frame(0.5, 0.5, false, None);
        for (x, ctrl, n) in [
            (0.5, false, 1),
            (1.75, true, 2),
            (0.5, true, 1),
            (1.11, false, 0),
        ] {
            frame(x, 0.5, ctrl, Some(true));
            assert_eq!(frame(x, 0.5, ctrl, Some(false)), n);
        }
        frame(1.7, 0.5, false, Some(true));
        frame(4.7, 0.7, false, None);
        assert_eq!(frame(4.7, 0.7, false, Some(false)), 4);
    }
}
