// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
//! Local draft preview. All timing and spatial samples are illustrative.
use super::*;
use crate::{
    keyboard::surface::{Board, Keys, DARK},
    model::{KeyboardLayout, PreviewRate},
};
use egui::{vec2, Color32, Ui, Vec2};
use glospace_core::presets::OuterEffect;

type Rgb = [u8; 3];
const BLACK: Rgb = [0; 3];
fn scale(rgb: Rgb, t: f32) -> Rgb {
    rgb.map(|c| (c as f32 * t).round() as u8)
}
fn peak(rgb: Rgb, raw: u8) -> Rgb {
    scale(rgb, brightness::gain(raw) as f32 / 100.)
}
#[derive(Clone, Copy)]
enum Base {
    Solid(Rgb),
    Pulse(BreathingPreview),
    Palette(PaletteEffect, u8, u8),
    Motion(OuterEffect, u8, Rgb),
    Trace(u8, Rgb),
    Unknown,
}
impl Base {
    fn shared(plan: &PresetPlan, scope: &PresetLighting) -> Self {
        use PresetPlan::*;
        match plan {
            LinkedBreathing(b) => Self::Pulse(*b),
            BuiltinPreview(b) => match (b.palette(), b.effective_parameters()) {
                (Some(e), Some((level, speed))) => Self::Palette(e, speed, brightness::gain(level)),
                _ => Self::Solid(BLACK),
            },
            ReactivePreview(r) => {
                let rgb = peak(r.rgb(), r.effective_brightness());
                match r.effect() {
                    ReactiveEffect::RippleGraff => {
                        Self::Motion(OuterEffect::RippleGraff, r.effective_speed(), rgb)
                    }
                    ReactiveEffect::PassWithoutTrace => Self::Trace(r.effective_speed(), rgb),
                }
            }
            WavePreview(w) => Self::Motion(
                match w.wave() {
                    WaveEffect::Wave1 => OuterEffect::Wave1,
                    WaveEffect::Wave2 => OuterEffect::Wave2,
                },
                w.effective_speed(),
                peak(w.rgb(), w.effective_brightness()),
            ),
            PatternPreview(p) => {
                let rgb = peak(p.rgb(), p.effective_brightness());
                let effect = match p.effect() {
                    PatternEffect::Matrix2 => OuterEffect::Matrix2,
                    PatternEffect::Matrix3 => OuterEffect::Matrix3,
                    PatternEffect::FastRunWithoutTrace => OuterEffect::FastRunWithoutTrace,
                    PatternEffect::DigitalTimes => OuterEffect::DigitalTimes,
                    PatternEffect::Kamehemeha => OuterEffect::Kamehemeha,
                    PatternEffect::SpiralingWave => OuterEffect::SpiralingWave,
                    PatternEffect::Pingpong => OuterEffect::Pingpong,
                    PatternEffect::Surmount => return Self::Solid(rgb),
                };
                Self::Motion(effect, p.effective_speed(), rgb)
            }
            StaticComposition(v) => {
                if let Some((e, s)) = v.outer_effect() {
                    Self::Motion(e, s, v.outer_rgb)
                } else if let Some((e, s)) = v.outer_palette() {
                    Self::Palette(e, s, v.outer_level.gain())
                } else if let Some(b) = v.breathing {
                    Self::Pulse(b)
                } else {
                    Self::Solid(v.outer_rgb)
                }
            }
            _ => match scope {
                PresetLighting::Solid { color: c }
                | PresetLighting::Zones {
                    keybed: Some(c), ..
                } => Self::Solid(peak(c.rgb, c.brightness)),
                _ => Self::Unknown,
            },
        }
    }
    fn reactive(self) -> bool {
        matches!(
            self,
            Self::Trace(..)
                | Self::Motion(
                    OuterEffect::RippleGraff | OuterEffect::FastRunWithoutTrace,
                    ..
                )
        )
    }
    // Speeds are already quantized by preset_plan. Rates are illustrative
    // phase units per second, with the archived counter offsets where known.
    fn rate(self) -> f64 {
        use OuterEffect::*;
        let threshold = |s: u8| 21. - f64::from(s) / 5.;
        match self {
            Self::Pulse(b) => 0.33 * (0.25 + f64::from(b.effective_speed()) / 100.),
            Self::Palette(e, s, _) => match e {
                PaletteEffect::GloriousMode => f64::from(s) / 50.,
                PaletteEffect::Rainbow => 6.4 * f64::from(s) / 50.,
                PaletteEffect::AcidMode => 1.70 * f64::from(s) / 50.,
                PaletteEffect::HeartbeatSensor => 165. / (40. + 5. * threshold(s)),
            },
            Self::Motion(e, s, _) => {
                let t = threshold(s);
                let speed = f64::from(s);
                match e {
                    Wave1 => (speed + 3.) / 19.,
                    SpiralingWave => (speed + 3.) / 26.,
                    Wave2 => 0.29 + 0.0077 * speed,
                    Matrix2 => 0.105 * 21. / (t + 10.),
                    Matrix3 => 0.89 * 16. / (t + 5.),
                    DigitalTimes => {
                        if t < 10. {
                            25. / (t + 5.)
                        } else {
                            20. / (t + 5.)
                        }
                    }
                    Pingpong => 26. / (t + 5.),
                    Kamehemeha => 10. / (20. + 2. * t),
                    RippleGraff => 1. / (1.8 - 0.012 * speed.max(2.)),
                    FastRunWithoutTrace => 0.34 + 0.0136 * speed,
                }
            }
            Self::Trace(s, _) => 1. / (1.8 - 0.012 * f64::from(s)),
            _ => 0.,
        }
    }

    fn effect(self) -> &'static str {
        match self {
            Self::Motion(e, ..) => e.label(),
            Self::Palette(e, ..) => e.label(),
            Self::Trace(..) => "Trace",
            Self::Pulse(..) => "Breathing",
            _ => "Static",
        }
    }
    fn still(self) -> f32 {
        match self {
            Self::Pulse(_) | Self::Trace(..) => 0.,
            Self::Motion(OuterEffect::Matrix2 | OuterEffect::Matrix3, ..) => 113. / 60.,
            Self::Motion(OuterEffect::DigitalTimes, ..) => 0.8,
            Self::Motion(OuterEffect::Kamehemeha, ..) => 0.31,
            _ => 0.25,
        }
    }
    fn moving(self) -> bool {
        match self {
            Self::Palette(_, _, gain) => gain != 0,
            Self::Motion(_, _, rgb) | Self::Trace(_, rgb) => rgb != BLACK,
            Self::Pulse(b) => peak(b.rgb(), b.effective_brightness()) != BLACK,
            _ => false,
        }
    }
}

// Anchor only on effect, input or speed changes. Rendering more frames
// cannot accelerate a cycle, and editing speed preserves its current position.
#[derive(Clone, Copy, Default)]
struct Clock {
    effect: &'static str,
    anchor: f64,
    phase: f64,
    rate: f64,
    origin: Option<Vec2>,
}

impl Clock {
    fn sample(
        &mut self,
        base: Base,
        now: f64,
        click: Option<Vec2>,
        animated: bool,
    ) -> (f32, Vec2, bool) {
        let effect = base.effect();
        let rate = base.rate();
        if self.effect != effect || (base.reactive() && click.is_some()) {
            *self = Self {
                effect,
                anchor: now,
                phase: 0.,
                rate,
                origin: click,
            };
        }
        let phase = self.phase + (now - self.anchor).max(0.) * self.rate;
        if rate != self.rate {
            self.anchor = now;
            self.phase = phase;
            self.rate = rate;
        }
        let origin = self.origin.unwrap_or(Vec2::splat(0.5));
        if !animated {
            return (base.still(), origin, true);
        }
        let active = match base {
            Base::Trace(..) => self.origin.is_some() && phase < 1.,
            Base::Motion(OuterEffect::RippleGraff, ..) => self.origin.is_some() && phase < 1.45,
            Base::Motion(OuterEffect::FastRunWithoutTrace, ..) => {
                self.origin.is_some()
                    && phase
                        < f64::from(origin.x.max(1. - origin.x)) + rate * f64::from(motion::TRAIL)
            }
            _ => true,
        };
        (phase as f32, origin, active)
    }
}

// Build the short list of live spots once per frame, outside the key loop.
struct Frame {
    base: Base,
    time: f32,
    origin: Vec2,
    spots: Vec<(Vec2, f32, f32)>,
}
impl Frame {
    fn new(base: Base, time: f32, origin: Vec2) -> Self {
        let mut spots = Vec::new();
        if let Base::Motion(OuterEffect::DigitalTimes, _, _) = base {
            motion::digital_spots((time * 60.) as u64, 20, 100, |x, y, l| {
                spots.push((vec2(x, y), 30., l))
            });
        }
        Self {
            base,
            time,
            origin,
            spots,
        }
    }
    fn strips(&self) -> ([[u8; 3]; 6], [[u8; 3]; 6], Rgb) {
        let frame = self.time * 60.;
        match self.base {
            Base::Palette(e, _, g) => composition::palette_frame(e, 50, g, frame),
            Base::Motion(e, _, rgb) => {
                // Preserve distinct LED strip groups for waves and scattered fades.
                // Spatial sweeps and reactions sample the very same field as keys.
                composition::rgb_frame(e, rgb, frame, |p| self.pixel(p))
            }
            Base::Trace(..) | Base::Unknown => ([BLACK; 6], [BLACK; 6], BLACK),
            _ => {
                let rgb = self.pixel(Vec2::ZERO);
                ([rgb; 6], [rgb; 6], rgb)
            }
        }
    }
    fn pixel(&self, p: Vec2) -> Rgb {
        let frame = self.time * 60.;
        let canvas = vec2(750., 372.);
        let (effect, rgb) = match self.base {
            Base::Solid(c) => return c,
            Base::Unknown => return BLACK,
            Base::Palette(e, _, g) => {
                return scale(palette::pixel(e, p.x, p.y, frame, 50.), g as f32 / 100.)
            }
            Base::Pulse(b) => {
                return scale(
                    peak(b.rgb(), b.effective_brightness()),
                    0.5 + 0.5 * (self.time * std::f32::consts::TAU).cos(),
                )
            }
            Base::Trace(_, rgb) => {
                let age = self.time;
                return if ((p - self.origin) * canvas).length() < 37. {
                    scale(rgb, (1. - age).max(0.))
                } else {
                    BLACK
                };
            }
            Base::Motion(e, _, c) => (e, c),
        };
        use OuterEffect::*;
        let level = match effect {
            Wave1 => band_intensity(BandStyle::Wave1, p, self.time * 105., 1.),
            Wave2 => motion::wave2(p, self.time),
            SpiralingWave => band_intensity(BandStyle::Spiraling, p, self.time * 105., 1.),
            DigitalTimes => self
                .spots
                .iter()
                .filter(|(pos, r, _)| ((p - *pos) * canvas).length_sq() < r * r)
                .fold(0_f32, |a, (_, _, l)| a.max(*l)),
            Matrix2 | Matrix3 => motion::matrix(p, self.time, effect == Matrix3),
            RippleGraff => motion::ripple(((p - self.origin) * canvas).length(), self.time),
            FastRunWithoutTrace => {
                motion::fast_run(p - self.origin, self.time, self.base.rate() as f32)
            }
            Pingpong => motion::pingpong(p.x, self.time),
            Kamehemeha => motion::kamehemeha(p, self.time),
        };
        scale(rgb, level)
    }
}

pub(super) fn board(ui: &mut Ui, preset: &mut Preset) {
    let Some(scope) = &preset.lighting else {
        return;
    };
    let plan = preset_plan(preset, 0, 0);
    let mut board = Board::new(ui, preset.layout);
    let id = ui.make_persistent_id(("light-selection", preset.layout.label()));
    let mut selected = ui
        .data_mut(|d| d.remove_temp::<Keys>(id))
        .unwrap_or_default();
    let editable = matches!(
        scope,
        PresetLighting::StaticComposition { .. } | PresetLighting::PerKey { .. }
    );
    board.interact(ui, &mut selected, true);
    let base = plan
        .as_ref()
        .map_or(Base::Unknown, |p| Base::shared(p, scope));
    let rate = crate::app::views::settings::preview_rate(ui);
    let animated = rate != PreviewRate::Disabled;
    let now = ui.input(|i| i.time);
    let click = board.pointer_unit().map(|pos| pos / motion::SIZE);
    let (time, origin, active) = ui.data_mut(|d| {
        d.get_temp_mut_or_default::<Clock>(id.with("clock"))
            .sample(base, now, click, animated)
    });
    let frame = Frame::new(base, time, origin);
    let (left, right, badge) = if active {
        frame.strips()
    } else {
        ([BLACK; 6], [BLACK; 6], BLACK)
    };
    let tick = if animated {
        ((now % 4.) * 1000.) as u32
    } else {
        0
    };
    let pulsing = match &plan {
        Ok(PresetPlan::StaticComposition(v)) => v.has_breathing_overrides(),
        Ok(PresetPlan::PerKeyBreathing(keys)) => keys.values().any(|k| k.breathing()),
        _ => false,
    };
    board.paint(ui, &selected, Some([left, right]), |key, pos| {
        let id = key.logical_id;
        let (rgb, custom) = match &plan {
            Ok(PresetPlan::StaticComposition(v)) => {
                let (c, _, custom) = composition::cell(v, id, badge, tick);

                (c, custom)
            }
            Ok(PresetPlan::PerKeyBreathing(keys)) => {
                let Some(k) = keys.get(id) else {
                    return (DARK, false);
                };

                (k.sample(tick), true)
            }
            _ => {
                if let PresetLighting::PerKey { keys } = scope {
                    let Some(k) = keys.get(id) else {
                        return (DARK, false);
                    };
                    (scale(k.rgb, k.brightness as f32 / 100.), true)
                } else if matches!(base, Base::Unknown) {
                    return (DARK, false);
                } else if !active {
                    (BLACK, false)
                } else if id == "Badge" {
                    (badge, false)
                } else {
                    (frame.pixel(pos.to_vec2() / motion::SIZE), false)
                }
            }
        };
        (Color32::from_rgb(rgb[0], rgb[1], rgb[2]), custom)
    });
    if animated
        && (pulsing || (active && base.moving()))
        && ui.is_rect_visible(board.response.rect)
        && ui.input(|i| i.focused && i.viewport().minimized != Some(true))
    {
        // egui 0.36 subtracts predicted_dt from a delayed repaint. With
        // nonblocking swaps the old 33 ms request became roughly 16 ms.
        let prediction = ui.input(|i| std::time::Duration::from_secs_f32(i.predicted_dt));
        ui.ctx().request_repaint_after(
            std::time::Duration::from_secs_f64(if rate == PreviewRate::Fps60 {
                1. / 60.
            } else {
                1. / 30.
            }) + prediction,
        );
    }
    if animated && base.reactive() {
        board
            .response
            .clone()
            .on_hover_text("Click a key to preview its reaction.");
    }
    board.toolbar(ui, &mut selected);
    if let Some(PresetLighting::PerKey { keys } | PresetLighting::StaticComposition { keys, .. }) =
        &mut preset.lighting
    {
        if !keys.is_empty() && ui.small_button("Clear custom colors").clicked() {
            keys.clear();
        }
    }
    if !selected.is_empty() {
        if editable {
            edit(ui, preset, &board, &selected);
        } else {
            ui.small(format!(
                "{} selected · Switch to Individual keys to edit.",
                selected.len()
            ));
        }
    }
    ui.data_mut(|d| d.insert_temp(id, selected));
}

fn edit(ui: &mut Ui, preset: &mut Preset, board: &Board, selected: &Keys) {
    let (table, default, inherit) = match &mut preset.lighting {
        Some(PresetLighting::StaticComposition { keys, keybed, .. }) => (
            keys,
            KeyOverride::from(keybed.clone()),
            "Use keybed default",
        ),
        Some(PresetLighting::PerKey { keys }) => (
            keys,
            KeyOverride {
                rgb: [0, 203, 255],
                brightness: 100,
                breathing: false,
            },
            "Follow shared effect",
        ),
        _ => return,
    };
    let get = |id: &String| table.get(id).unwrap_or(&default);
    let first = get(selected.first().unwrap());
    let mut color = first.rgb;
    let mut level = first.brightness;
    let mut mode = first.breathing;
    let mut clear = false;
    let mut set = false;
    let mixed = selected.iter().any(|id| {
        get(id) != first || table.contains_key(id) != table.contains_key(selected.first().unwrap())
    });
    let (rgb, brightness) = ui
        .horizontal_wrapped(|ui| {
            // The badge has a light but is not a key.
            let keys = selected.iter().filter(|id| *id != "Badge").count();
            ui.strong(match (keys, keys < selected.len()) {
                (0, true) => "Selected badge".to_owned(),
                (n, true) => format!("Selected keys · {n} and badge"),
                (n, false) => format!("Selected keys · {n}"),
            });
            if mixed {
                ui.label("Mixed");
            }
            if ui
                .button(if selected.contains("Badge") {
                    "Remove overrides"
                } else {
                    inherit
                })
                .clicked()
            {
                clear = true;
            }
            set |= crate::app::theme::option(
                ui,
                !mixed && !mode && table.contains_key(selected.first().unwrap()),
                "Steady",
            )
            .clicked();
            if set {
                mode = false;
            }
            if preset.layout == KeyboardLayout::Iso
                && crate::app::theme::option(ui, !mixed && mode, "Breathing").clicked()
            {
                mode = true;
                set = true;
            }
            let rgb = super::rgb(ui, &mut color);
            let brightness =
                theme::slider(ui, egui::Slider::new(&mut level, 0..=100).text("Peak %")).changed();
            (rgb, brightness)
        })
        .inner;
    if clear {
        table.retain(|name, _| !selected.contains(name));
    } else if rgb || brightness || set {
        for key in selected {
            let item = table.entry(key.clone()).or_insert_with(|| default.clone());
            if set {
                item.breathing = mode;
            }
            if rgb {
                item.rgb = color;
            }
            if brightness {
                item.brightness = level;
            }
        }
        board.remember(ui, selected);
    }
}

#[cfg(test)]
pub(super) fn sample_strips(
    effect: OuterEffect,
    speed: u8,
    peak: Rgb,
    frame: f32,
) -> ([[u8; 3]; 6], [[u8; 3]; 6], Rgb) {
    let base = Base::Motion(effect, speed, peak);
    Frame::new(base, frame / 60. * base.rate() as f32, Vec2::splat(0.5)).strips()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn delay(effect: PresetLighting, minimized: bool, focused: bool, visible: bool) -> Duration {
        at_rate(effect, minimized, focused, visible, PreviewRate::Fps30)
    }
    fn at_rate(
        effect: PresetLighting,
        minimized: bool,
        focused: bool,
        visible: bool,
        rate: PreviewRate,
    ) -> Duration {
        let ctx = egui::Context::default();
        let mut preset = Preset::empty("Preview", KeyboardLayout::Iso);
        preset.kind = PresetKind::Lighting;
        preset.lighting = Some(effect);
        let original = preset.clone();
        let mut delay = Duration::ZERO;
        for i in 0..6 {
            let mut input = egui::RawInput {
                focused,
                time: Some(i as f64 / 30.),
                ..Default::default()
            };
            input
                .viewports
                .get_mut(&egui::ViewportId::ROOT)
                .unwrap()
                .minimized = Some(minimized);
            let mut output = ctx.run_ui(input, |ui| {
                crate::app::views::settings::presentation(
                    ui,
                    crate::model::Preferences {
                        preview_rate: rate,
                        ..Default::default()
                    },
                );
                if !visible {
                    ui.set_clip_rect(egui::Rect::NOTHING);
                }
                board(ui, &mut preset);
            });
            output.textures_delta.clear();
            delay = output.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
        }
        assert_eq!(preset, original);
        delay
    }
    #[test]
    fn only_visible_active_motion_schedules_frames() {
        let color = Color {
            rgb: [90, 22, 180],
            brightness: 45,
        };
        let breathing = PresetLighting::LinkedBreathing {
            color: color.clone(),
            speed: 50,
        };
        let interval = delay(breathing.clone(), false, true, true);
        assert_eq!(interval, Duration::from_secs_f64(1. / 30.));
        assert_eq!(
            at_rate(breathing.clone(), false, true, true, PreviewRate::Fps60),
            Duration::from_secs_f64(1. / 60.)
        );
        assert_eq!(
            at_rate(breathing.clone(), false, true, true, PreviewRate::Disabled),
            Duration::MAX
        );
        for (minimized, focused, visible) in [
            (true, true, true),
            (false, false, true),
            (false, true, false),
        ] {
            assert_eq!(
                delay(breathing.clone(), minimized, focused, visible),
                Duration::MAX
            );
        }
        for effect in [
            PresetLighting::Off {},
            PresetLighting::Solid {
                color: color.clone(),
            },
            PresetLighting::RippleGraff {
                color: color.clone(),
                speed: 50,
            },
            PresetLighting::PassWithoutTrace { color, speed: 70 },
        ] {
            assert_eq!(delay(effect, false, true, true), Duration::MAX);
        }
    }

    #[test]
    fn fast_run_click_selects_and_launches_a_line_at_the_hit_key() {
        let ctx = egui::Context::default();
        let mut preset = Preset::empty("Fast", KeyboardLayout::Iso);
        preset.kind = PresetKind::Lighting;
        preset.lighting = Some(PresetLighting::FastRunWithoutTrace {
            color: Color {
                rgb: [255, 0, 0],
                brightness: 95,
            },
            speed: 50,
        });
        let mut clock = Clock::default();
        let mut selected = Keys::new();
        // F1 lies well away from the previous fixed reaction center.
        let hit = vec2(1.75, 0.5);
        let pos = ((hit + Vec2::splat(0.5)) * 56.).to_pos2();
        for down in [None, Some(true), Some(false)] {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    vec2(56. * 17.2, 1050.),
                )),
                events: down.map_or_else(Vec::new, |d| crate::app::render::press(pos, d)),
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                board(ui, &mut preset);
                let id = ui.make_persistent_id(("light-selection", preset.layout.label()));
                selected = ui.data(|d| d.get_temp(id)).unwrap();
                clock = ui.data(|d| d.get_temp(id.with("clock"))).unwrap();
            });
            output.textures_delta.clear();
        }
        assert!(selected.contains("F1"));
        let origin = clock.origin.unwrap();
        assert!((origin * motion::SIZE - hit).length() < 0.001);
        let base = Base::Motion(OuterEffect::FastRunWithoutTrace, 50, [255, 0, 0]);
        assert_eq!(Frame::new(base, 0., origin).pixel(origin), [255, 0, 0]);
        let line = Frame::new(base, 0.25, origin);
        assert!(line.pixel(origin)[0] > 0 && line.pixel(origin)[0] < 255);
        assert_eq!(line.pixel(origin + vec2(0.25, 0.)), [255, 0, 0]);
        assert_eq!(line.pixel(origin + vec2(0., 0.25)), BLACK);
        assert!(!clock.sample(base, clock.anchor + 3., None, true).2);
    }

    #[test]
    fn matrix_scatter_has_independent_keys_and_a_fully_lit_inverted_opening() {
        use OuterEffect::*;
        let frame = |e, t| Frame::new(Base::Motion(e, 50, [240; 3]), t, Vec2::ZERO);
        let sample = |f: &Frame, i: usize| {
            f.pixel(vec2(
                ((i % 16) as f32 + 0.5) / 16.,
                ((i / 16) as f32 + 0.5) / 6.,
            ))[0]
        };
        let opening = frame(Matrix3, 0.);
        assert!((0..96).all(|i| sample(&opening, i) == 240));
        for e in [Matrix2, Matrix3] {
            for t in [1.5, 2., 2.6, 5.2, 10.1] {
                let f = frame(e, t);
                let changed = |i| {
                    if e == Matrix2 {
                        sample(&f, i) > 75
                    } else {
                        sample(&f, i) < 165
                    }
                };
                let active = (0..96).filter(|&i| changed(i)).count();
                assert!((10..42).contains(&active), "{e:?} {t} {active}");
                let isolated = (1..95)
                    .filter(|&i| changed(i) && !changed(i - 1) && !changed(i + 1))
                    .count();
                assert!(isolated >= 5, "{e:?} {t} {isolated}");
            }
        }
        let p = Vec2::ZERO;
        assert!(frame(Matrix2, 0.05).pixel(p)[0] > 230);
        assert!(frame(Matrix2, 0.2).pixel(p)[0] > 140);
        assert_eq!(frame(Matrix3, 1.51).pixel(p), BLACK);
        assert_eq!(frame(Matrix3, 1.8).pixel(p), [240; 3]);
    }

    #[test]
    fn physical_feedback_rates_and_frame_cadence() {
        use OuterEffect::*;
        for (e, old, factor) in [
            (Wave1, 53. / 22., 1.1),
            (Wave2, 0.375, 1.5),
            (SpiralingWave, 53. / 47., 1.5),
            (Pingpong, 15.5 / 16., 1.6),
        ] {
            assert!(Base::Motion(e, 50, [255; 3]).rate() > old * factor);
        }
        assert!(
            Base::Pulse(BreathingPreview::new([255; 3], 95, 50).unwrap()).rate() > 0.245 * 0.75
        );
        assert!(Base::Palette(PaletteEffect::Rainbow, 50, 100).rate() > 3.55 * 1.7);
        assert!(Base::Motion(Matrix2, 50, [255; 3]).rate() < 0.15);
        for effect in OuterEffect::ALL {
            let at = |fps| {
                let base = Base::Motion(effect, 50, [255; 3]);
                let mut clock = Clock::default();
                let mut phase = 0.;
                for i in 0..=fps {
                    phase = clock
                        .sample(
                            base,
                            i as f64 / fps as f64,
                            (i == 0).then_some(Vec2::ZERO),
                            true,
                        )
                        .0;
                }
                (phase, Frame::new(base, phase, Vec2::ZERO).strips())
            };
            assert_eq!(at(30), at(60));
        }
    }

    #[test]
    fn pingpong_is_vertical_and_strips_share_its_reversal() {
        let rgb = [100; 3];
        let frame = |t| Frame::new(Base::Motion(OuterEffect::Pingpong, 50, rgb), t, Vec2::ZERO);
        for (t, x) in [(0., 0.), (0.25, 0.5), (0.5, 1.), (0.75, 0.5), (1., 0.)] {
            let f = frame(t);
            for y in [0., 0.25, 0.5, 1.] {
                assert_eq!(f.pixel(vec2(x, y)), rgb);
                assert_eq!(f.pixel(vec2(x + 3. / motion::SIZE.x, y)), BLACK);
            }
            let (left, right, _) = f.strips();
            assert_eq!(left, [f.pixel(Vec2::ZERO); 6]);
            assert_eq!(right, [f.pixel(Vec2::X); 6]);
        }
        assert_eq!(
            frame(0.4).pixel(vec2(0.8, 0.)),
            frame(0.6).pixel(vec2(0.8, 0.))
        );
    }

    #[test]
    fn digital_times_doubles_births_without_retiming_existing_fades() {
        let base = Base::Motion(OuterEffect::DigitalTimes, 50, [255; 3]);
        let frame = |tick: u32| Frame::new(base, (tick as f32 + 0.1) / 60., Vec2::ZERO);
        assert!(frame(19).spots.is_empty());
        let first = frame(20).spots[0];
        let later = frame(40);
        assert!(later.spots.iter().any(|s| s.2 == 1.));
        assert!(later
            .spots
            .iter()
            .any(|s| s.0 == first.0 && (s.2 - 0.82).abs() < 0.001));
    }

    #[test]
    fn speed_is_positive_and_graded_for_each_effect() {
        let graded = |start, base: &dyn Fn(u8) -> Base| {
            for s in (start..100).step_by(5) {
                assert!(base(s).rate() > 0.);
                assert!(
                    base(s + 5).rate() > base(s).rate(),
                    "{} {s}",
                    base(s).effect()
                );
            }
        };
        for e in OuterEffect::ALL {
            graded(0, &|s| Base::Motion(e, s, [200; 3]));
        }
        use PaletteEffect::*;
        for e in [GloriousMode, AcidMode, Rainbow, HeartbeatSensor] {
            graded(5, &|s| Base::Palette(e, s, 100));
        }
        graded(0, &|s| Base::Trace(s, [200; 3]));
        let pulse = |s| Base::Pulse(BreathingPreview::new([100; 3], 95, s).unwrap());
        graded(0, &pulse);
        assert_eq!(pulse(74).rate(), pulse(75).rate());
        let digital = |s| Base::Motion(OuterEffect::DigitalTimes, s, [200; 3]).rate();
        assert!(digital(60) - digital(55) > digital(55) - digital(50));
    }

    #[test]
    fn changing_rate_or_color_preserves_phase_at_both_refresh_rates() {
        let sample = |fps| {
            let mut clock = Clock::default();
            let base = |s, c| Base::Motion(OuterEffect::Wave2, s, [c; 3]);
            let mut phase = 0.;
            for i in 0..=fps {
                phase = clock
                    .sample(base(25, 240), i as f64 / fps as f64, None, true)
                    .0;
            }
            assert_eq!(phase, clock.sample(base(85, 150), 1., None, true).0);
            let next = clock.sample(base(85, 150), 2., None, true).0;
            assert!(next - phase > phase);
            assert_eq!(
                clock.sample(base(85, 150), 3., None, false),
                clock.sample(base(85, 150), 4., None, false)
            );
            next
        };
        assert_eq!(sample(30), sample(60));
    }

    #[test]
    fn keypress_preview_is_local_and_continuous_sampling_uses_elapsed_time() {
        let rgb = [255, 100, 8];
        let origin = vec2(0.35, 0.25);
        let trace = Base::Trace(75, rgb);
        let start = Frame::new(trace, 0., origin);
        assert_eq!(start.pixel(origin), rgb);
        assert_eq!(start.pixel(Vec2::ZERO), BLACK);
        assert_eq!(Frame::new(trace, 2., origin).pixel(origin), BLACK);
        let b = Base::Pulse(BreathingPreview::new(rgb, 95, 75).unwrap());
        let sample = |time| Frame::new(b, time, origin).pixel(origin);
        assert_eq!(sample(0.), sample(1.));
        assert_eq!(sample(0.5), BLACK);
        assert_ne!(sample(0.), sample(0.25));
    }
}
