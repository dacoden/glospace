// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
//! Desktop palette approximations, except for the firmware-derived Heartbeat sketch.
//! Physical colors, coordinates and cadence are not calibrated.
use super::{egui, PaletteEffect};

const COLORS: [[u8; 3]; 10] = [
    [255, 0, 0],
    [255, 154, 0],
    [208, 222, 33],
    [79, 220, 74],
    [63, 218, 216],
    [47, 201, 226],
    [28, 127, 238],
    [95, 21, 242],
    [186, 12, 248],
    [251, 7, 217],
];

fn blend(index: f32) -> [u8; 3] {
    let i = index.rem_euclid(COLORS.len() as f32);
    let a = COLORS[i as usize % COLORS.len()];
    let b = COLORS[(i as usize + 1) % COLORS.len()];
    std::array::from_fn(|c| egui::lerp(f32::from(a[c])..=f32::from(b[c]), i.fract()).round() as u8)
}

// LED application 0x3da4 / 0x2f5e. Successive row indices bounce
// between 0 and 5. Show paired expanding points with reproducible hues
// instead of trying to predict the controller's PRNG or exact LED map.
fn heartbeat(x: f32, y: f32, frame: f32, speed: f32) -> [u8; 3] {
    const INKS: [[u8; 3]; 6] = [
        [255, 0, 0],
        [255, 85, 0],
        [255, 255, 0],
        [0, 255, 0],
        [0, 255, 255],
        [0, 0, 255],
    ];
    let ticks = 40. + 5. * (21. - speed / 5.);
    let step = (frame * 8. / ticks) as usize + 10;
    let col = (x * 16.) as usize;
    let row = (y * 6.) as usize;
    let age = col.abs_diff(6);
    let wave = step - age;
    if row == 5usize.abs_diff((wave + 5) % 10) {
        INKS[(wave * 5 + col * 3) % INKS.len()]
    } else {
        [0; 3]
    }
}

pub(super) fn glorious_group(group: f32, frame: f32, speed: f32) -> [u8; 3] {
    blend(group - frame * speed * 0.0005)
}

pub(super) fn pixel(effect: PaletteEffect, x: f32, y: f32, frame: f32, speed: f32) -> [u8; 3] {
    let phase = frame * speed;
    match effect {
        PaletteEffect::GloriousMode => {
            let radius = (x - 0.52).hypot((y - 0.26) * 0.496);
            glorious_group((radius * 15.7).min(9.), frame, speed)
        }
        PaletteEffect::AcidMode => blend(phase * 0.0002),
        PaletteEffect::Rainbow => {
            let [r, g, b] = blend(y * 9.);
            let mut hue = egui::ecolor::Hsva::from_srgb([r, g, b]);
            hue.h = (hue.h - phase / 36000.).rem_euclid(1.);
            hue.to_srgb()
        }
        PaletteEffect::HeartbeatSensor => heartbeat(x, y, frame, speed),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn previews_distinguish_radial_uniform_and_vertical_motion() {
        use PaletteEffect::*;
        let initial = |effect, x, y| pixel(effect, x, y, 0., 50.);
        assert_ne!(
            initial(GloriousMode, 0.52, 0.26),
            initial(GloriousMode, 0., 0.26)
        );
        assert_eq!(initial(AcidMode, 0., 0.), initial(AcidMode, 1., 1.));
        assert_eq!(initial(Rainbow, 0., 0.), initial(Rainbow, 1., 0.));
        assert_ne!(initial(Rainbow, 0., 0.), initial(Rainbow, 0., 1.));
        for effect in [GloriousMode, AcidMode, Rainbow] {
            assert_ne!(
                initial(effect, 0., 86. / 372.),
                pixel(effect, 0., 86. / 372., 30., 50.)
            );
        }
    }

    #[test]
    fn heartbeat_shows_moving_multicolor_points() {
        let grid = |frame, speed| {
            (0..16)
                .map(|col| {
                    (0..6)
                        .map(|row| {
                            heartbeat(
                                (col as f32 + 0.5) / 16.,
                                (row as f32 + 0.5) / 6.,
                                frame,
                                speed,
                            )
                        })
                        .collect::<Vec<_>>()
                })
                .collect::<Vec<_>>()
        };
        let still = grid(0., 75.);
        assert!(still
            .iter()
            .all(|col| col.iter().filter(|rgb| **rgb != [0; 3]).count() == 1));
        assert!(still.iter().flatten().any(|rgb| rgb[1] > 0 || rgb[2] > 0));
        assert_ne!(still, grid(10., 75.));
        assert_eq!(still, grid(10., 25.));
    }
}
