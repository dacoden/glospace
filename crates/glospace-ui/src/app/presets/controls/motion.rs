// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
//! Qualitative spatial samples for the wired ISO board. Phase comes from
//! the preview clock. Widths and distances use key units unless noted.
use super::spot_batch;
use eframe::egui::{self, vec2, Vec2};
pub(super) const SIZE: Vec2 = Vec2::new(16.2, 6.3);

fn band(distance: f32, half_width: f32) -> f32 {
    (half_width + 0.5 - distance.abs()).clamp(0., 1.)
}

// Wave 1 projects the 750 × 372 canvas onto (1200, -372).
// Use the same slope but allow a single shadow to leave completely.
pub(super) fn wave2(p: Vec2, phase: f32) -> f32 {
    const TILT: f32 = 372. / 1200. * 372. / 750.;
    const WIDTH: f32 = 0.24;
    let crest = egui::lerp((-TILT - WIDTH - 0.01)..=(1. + WIDTH + 0.01), phase.fract());
    ((p.x - p.y * TILT - crest).abs() / WIDTH).min(1.)
}

pub(super) fn pingpong(x: f32, phase: f32) -> f32 {
    let center = 1. - (2. * phase.fract() - 1.).abs();
    band((x - center) * SIZE.x, 2.)
}

// Trail lifetime in preview seconds, independent of front velocity.
pub(super) const TRAIL: f32 = 0.92;
pub(super) fn fast_run(delta: Vec2, phase: f32, velocity: f32) -> f32 {
    let lag = phase - delta.x.abs();
    let level = if lag < 0. {
        band(lag * SIZE.x, 0.9)
    } else {
        (1. - lag / (velocity * TRAIL)).max(0.)
    };
    level * band(delta.y * SIZE.y, 0.52)
}

// A stable seed per physical sample, with no interpolation between neighbours.
// Vary both period and offset so the same set of keys does not pulse together.
pub(super) fn matrix(p: Vec2, time: f32, inverted: bool) -> f32 {
    let point = (p * SIZE * 16.).round();
    let mut hash = (point.x as u32 + 521 * point.y as u32).wrapping_mul(0x9e3779b9);
    hash = (hash ^ (hash >> 16)).wrapping_mul(0x85ebca6b);
    let offset = (hash >> 16) as f32 / 65536.;
    let phase = time * (0.8 + (hash & 255) as f32 / 640.) + offset;
    // The first dark pulse starts only after the lit Matrix 3 opening.
    if inverted && phase < 1. {
        return 1.;
    }
    let age = phase.fract();
    let pulse = if inverted {
        (age / 0.21).min((0.42 - age) / 0.21)
    } else {
        (age / 0.04).min((0.39 - age) / 0.35)
    }
    .clamp(0., 1.);
    let level = pulse * pulse * (3. - 2. * pulse);
    if inverted {
        1. - level
    } else {
        level
    }
}

pub(super) fn ripple(distance: f32, phase: f32) -> f32 {
    // Preserve the original 750-pixel front and soften only the trailing edge.
    let lag = phase - distance / 750.;
    let envelope = if lag < 0. {
        1. + lag * 750. / 65.
    } else {
        1. - lag / 0.32
    };
    envelope.max(0.) * (1. - distance / 750.).max(0.15)
}

pub(super) fn kamehemeha(p: Vec2, phase: f32) -> f32 {
    let v = (p - Vec2::splat(0.5)) * SIZE;
    let t = phase.fract();
    let bundles = |c: Vec2| band((v - c).length().min((v + c).length()), 1.5);
    let radius = 2.35;
    if t < 0.2 {
        let start = SIZE * 0.5 - Vec2::splat(0.6);
        return bundles(egui::lerp(start..=vec2(radius, 0.), t / 0.2));
    }
    let chevrons = |tip: f32| band(v.x.abs() + 0.65 * v.y.abs() - tip, 1.15);
    if t >= 0.76 {
        return chevrons(egui::lerp(radius..=(SIZE.x * 0.5 + 3.8), (t - 0.76) / 0.24));
    }
    // Two revolving highlights merge into a ring, collapse, reopen, then split.
    let size = ((t - 0.52).abs() / 0.16).min(1.);
    let r = radius * size;
    let axis = Vec2::angled((t - 0.2) * std::f32::consts::TAU * 3.);
    let lobes = bundles(axis * r);
    let ring = band(v.length() - r, 0.85) * (0.55 + 0.45 * lobes);
    let swirl = egui::lerp(lobes..=ring, ((t - 0.2) / 0.1).min(1.)) * size.min(0.3) / 0.3;
    egui::lerp(swirl..=chevrons(radius), ((t - 0.68) / 0.08).clamp(0., 1.))
}

pub(super) fn digital_spots(
    frame: u64,
    interval: u64,
    brightness: u8,
    mut draw: impl FnMut(f32, f32, f32),
) {
    // At most six live bursts, each fading by 0.9 percentage points per frame.
    let mut birth = frame - frame % interval;
    while birth > 0 {
        let alpha = (f32::from(brightness) - (frame - birth) as f32 * 0.9) / 100.;
        if alpha <= 0. {
            break;
        }
        spot_batch(birth, 5, |x, y| draw(x, y, alpha));
        birth -= interval;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn digital_bursts_fade_without_moving() {
        let spots = |frame| {
            let mut out = vec![];
            digital_spots(frame, 81, 45, |x, y, level| out.push((x, y, level)));
            out
        };
        assert!(spots(80).is_empty());
        let first = spots(81);
        assert!((5..=10).contains(&first.len()));
        let later = spots(82);
        assert_eq!((first[0].0, first[0].1), (later[0].0, later[0].1));
        assert!((later[0].2 - 0.441).abs() < 0.0001);
        assert!(spots(132).is_empty());
    }

    #[test]
    fn wave2_crosses_both_extremes_once_before_restarting() {
        let peak = |p| {
            (0..1000)
                .min_by(|a, b| wave2(p, *a as f32 / 1000.).total_cmp(&wave2(p, *b as f32 / 1000.)))
                .unwrap()
        };
        assert!(peak(Vec2::Y) < peak(Vec2::ZERO));
        assert!(peak(Vec2::ZERO) < peak(Vec2::splat(0.5)));
        assert!(peak(Vec2::splat(0.5)) < peak(Vec2::splat(1.)));
        assert!(peak(Vec2::splat(1.)) < peak(Vec2::X));
        for p in [Vec2::ZERO, Vec2::X, Vec2::Y, Vec2::splat(1.)] {
            assert!(wave2(p, peak(p) as f32 / 1000.) < 0.01);
            assert_eq!(wave2(p, 0.), 1.);
            assert_eq!(wave2(p, 0.999), 1.);
        }
    }

    #[test]
    fn fast_run_fades_in_seconds_independently_of_velocity() {
        let delta = vec2(0.35, 0.);
        for speed in [0.4, 1.5] {
            let at = |seconds| fast_run(delta, 0.35 + seconds * speed, speed);
            assert_eq!(at(0.), 1.);
            assert!(at(0.25) > 0.5);
            assert!(at(0.65) > 0.2);
            assert_eq!(at(TRAIL + 0.01), 0.);
        }
        assert_eq!(fast_run(delta, 0.2, 0.4), 0.);
        assert!(fast_run(delta, 0.75, 1.5) > 0.);
    }
    #[test]
    fn kamehemeha_corners_rotate_contract_reopen_and_exit() {
        let at = |x, y, t| kamehemeha(Vec2::splat(0.5) + vec2(x, y) / SIZE, t);
        assert!(at(-7., -2., 0.) > 0.9 && at(7., 2., 0.) > 0.9);
        assert_eq!(at(-7., 2., 0.), 0.);
        assert!(at(2.35, 0., 0.2) > at(0., 2.35, 0.2));
        assert!(at(2.35, 0., 0.29) < at(0., 2.35, 0.29));
        for t in [0.44, 0.60] {
            assert!(at(1.2, 0., t) > 0.45);
            assert_eq!(at(3., 0., t), 0.);
        }
        for x in 0..9 {
            assert_eq!(at(x as f32, 0., 0.52), 0.);
        }
        for sign in [-1., 1.] {
            assert!(at(7. * sign, 0., 0.88) > 0.9);
            assert!(at(5.5 * sign, 2.5, 0.88) > 0.9);
            assert_eq!(at(0., 0., 0.88), 0.);
            assert_eq!(at(7. * sign, 0., 0.999), 0.);
        }
    }

    #[test]
    fn ripple_holds_after_front_passes_without_accelerating() {
        assert_eq!(ripple(375., 0.5), 0.5);
        assert_eq!(ripple(375., 0.4), 0.);
        assert!(ripple(375., 0.7) > 0.);
        assert_eq!(ripple(375., 0.84), 0.);
    }
}
