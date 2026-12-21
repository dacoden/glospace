// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
use crate::{
    calculate_checksum, GmmkDevice, GmmkError, PER_KEY_COLOR_PAGE_SIZE,
    PER_KEY_LIGHTING_SLOT_COUNT, PER_KEY_MODE_PAGE_SIZE,
};
use std::thread;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PerKeyLighting {
    pub physical_key_id: u8,
    pub breathing: bool,
    pub red: u8,
    pub green: u8,
    pub blue: u8,
    pub brightness_percent: u8,
}

impl PerKeyLighting {
    /// Both override modes store already scaled peak bytes. It does not use base gain levels.
    pub fn scale_rgb(rgb: [u8; 3], brightness: u8) -> Result<[u8; 3], GmmkError> {
        if brightness > 100 {
            return Err(GmmkError::InvalidLightingBrightness(brightness));
        }
        Ok(rgb.map(|channel| ((u16::from(channel) * u16::from(brightness) + 50) / 100) as u8))
    }
}

pub(crate) struct PerKeyLightingPayloads {
    pub(crate) colors: Vec<[u8; 64]>,
    pub(crate) modes: Vec<[u8; 64]>,
}

/// E3F0 base lighting only. Files and protocol inputs always hold the original
/// CORE request. Only an explicit edit in the default scale calls from_gain.
/// Perceived brightness can vary by color and firmware revision.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BaseBrightness(u8);

impl BaseBrightness {
    pub fn from_core(percent: u8) -> Result<Self, GmmkError> {
        if percent > 100 {
            return Err(GmmkError::InvalidLightingBrightness(percent));
        }
        Ok(Self(percent))
    }

    /// Choose the first regular step at or above the requested base gain.
    /// Positive input selects nonzero gain. Level 20 is reserved for CORE compatibility.
    pub fn from_gain(percent: u8) -> Result<Self, GmmkError> {
        Self::from_core(percent)?;
        Ok(Self(if percent == 0 {
            0
        } else {
            (percent.div_ceil(5).max(2) - 1) * 5
        }))
    }

    pub fn core_percent(self) -> u8 {
        self.0
    }

    pub fn level(self) -> u8 {
        self.0.div_ceil(5)
    }

    /// Before animation, per-key overlays and optical response.
    pub fn gain(self) -> u8 {
        match self.level() {
            0 => 0,
            20 => 71,
            n => (n + 1) * 5,
        }
    }
}

impl std::fmt::Display for BaseBrightness {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "CORE brightness {}% · level {}/20 · estimated base gain {}/100",
            self.level() * 5,
            self.level(),
            self.gain()
        )?;
        if self.level() == 20 {
            f.write_str(" (can be dimmer than CORE 95%)")?;
        }
        Ok(())
    }
}

// CORE Keyboard V1, opaque custom RGB. Speed steps run in reverse order.
fn effect_fields(
    effect: u8,
    rgb: [u8; 3],
    brightness: u8,
    speed: u8,
) -> Result<[u8; 7], GmmkError> {
    let brightness = BaseBrightness::from_core(brightness)?;
    if speed > 100 {
        return Err(GmmkError::InvalidLightingSpeed(speed));
    }
    let [red, green, blue] = rgb;
    Ok([
        effect,
        20 - speed.div_ceil(5),
        brightness.level(),
        9,
        red,
        green,
        blue,
    ])
}

/// Chromatic subset of Keyboard V1. No user-specified RGB in this mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaletteEffect {
    GloriousMode,
    AcidMode,
    Rainbow,
    HeartbeatSensor,
}

impl PaletteEffect {
    pub fn label(self) -> &'static str {
        match self {
            Self::GloriousMode => "Glorious Mode",
            Self::AcidMode => "Acid Mode",
            Self::Rainbow => "Rainbow",
            Self::HeartbeatSensor => "Heartbeat Sensor",
        }
    }

    pub fn preview(self, brightness: u8, speed: u8) -> Result<BuiltinPreview, GmmkError> {
        if !(1..=100).contains(&speed) {
            return Err(GmmkError::InvalidEffectRate);
        }
        let wire = match self {
            Self::GloriousMode => 1,
            Self::AcidMode => 5,
            Self::Rainbow => 13,
            Self::HeartbeatSensor => 14,
        };
        BuiltinPreview::new(Some(self), wire, brightness, speed)
    }
}

/// Fixed chromatic reports and the parameterless Off report (None).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BuiltinPreview {
    palette: Option<PaletteEffect>,
    fields: [u8; 7],
}

impl BuiltinPreview {
    pub fn send(self, device: &GmmkDevice) -> Result<(), GmmkError> {
        self.validate_apply().map_err(GmmkError::Coordination)?;
        device.send_feature(&self.keybed_payload())
    }

    pub fn off() -> Self {
        // CORE hides both sliders but serializes the retained preset state.
        Self::new(None, 0, 60, 50).expect("CORE defaults are valid")
    }

    fn new(
        palette: Option<PaletteEffect>,
        wire: u8,
        brightness: u8,
        speed: u8,
    ) -> Result<Self, GmmkError> {
        // Model a fresh CORE state (opaque red), never a guessed live color.
        let mut fields = effect_fields(wire, [255, 0, 0], brightness, speed)?;
        fields[3] = 8; // RGB / chromatic rather than Customize.
        Ok(Self { palette, fields })
    }

    pub fn palette(self) -> Option<PaletteEffect> {
        self.palette
    }

    pub fn effective_parameters(self) -> Option<(u8, u8)> {
        self.palette
            .map(|_| (self.fields[2] * 5, (20 - self.fields[1]) * 5))
    }

    pub fn label(self) -> &'static str {
        self.palette.map_or("Off", PaletteEffect::label)
    }

    pub fn validate_apply(self) -> Result<(), String> {
        match self.palette {
            None => Ok(()), // Only off() constructs this fixed report.
            // All four constructors enforce CORE speeds 1–100 (wire 19–0).
            // Glorious cadence between samples is approximate, not a new wire mode.
            Some(
                PaletteEffect::GloriousMode
                | PaletteEffect::AcidMode
                | PaletteEffect::Rainbow
                | PaletteEffect::HeartbeatSensor,
            ) => Ok(()),
        }
    }

    pub fn keybed_payload(self) -> [u8; 64] {
        effect_payload(7, self.fields)
    }

    pub fn core_payloads(self) -> [[u8; 64]; 2] {
        [self.keybed_payload(), effect_payload(8, self.fields)]
    }
}

impl std::fmt::Display for BuiltinPreview {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if let (Some(effect), Some((brightness, speed))) =
            (self.palette, self.effective_parameters())
        {
            let note = match effect {
                PaletteEffect::GloriousMode => "CORE preview: radial gradient. Caps Lock coincided with multicolor side flashes.",
                PaletteEffect::AcidMode => "CORE preview: whole-field color fade. Caps Lock strip flashes appeared to follow the colors.",
                PaletteEffect::Rainbow => "CORE preview: vertical gradient. Caps Lock strip flashes appeared to follow the animation.",
                PaletteEffect::HeartbeatSensor => "Rainbow heartbeat motion observed hands-off. Additional keypress response unconfirmed. Caps Lock strip flashes appeared unrelated to the animation.",
            };
            let outer = match effect {
                PaletteEffect::GloriousMode | PaletteEffect::AcidMode | PaletteEffect::Rainbow =>
                    "Both strips animated behind static keys and a pinned badge. Unpinned badge motion is unverified.",
                PaletteEffect::HeartbeatSensor => "Offset pulses reached both strips behind static keys and a pinned badge. Unpinned badge motion is unverified.",
            };
            write!(
                f,
                "{} · {} · speed {speed}%. Chromatic mode. {note} A stayed red. {outer} ",
                effect.label(),
                BaseBrightness(brightness)
            )?;
        } else {
            f.write_str("Off · dark base. All zones went dark, masking the red A override. Caps Lock still flashed the side strips red. ")?;
        }
        f.write_str("One keybed report without override tables or a side report. A was red on the cyan reveal. Reconnect persistence unverified.")
    }
}

/// Validated linked effect fields shared by the preview and single-report plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BreathingPreview {
    fields: [u8; 7],
}

impl BreathingPreview {
    pub fn send(self, device: &GmmkDevice) -> Result<(), GmmkError> {
        device.send_feature(&self.payload())
    }

    pub fn new(rgb: [u8; 3], brightness: u8, speed: u8) -> Result<Self, GmmkError> {
        Ok(Self {
            fields: effect_fields(6, rgb, brightness, speed)?,
        })
    }

    /// The transport prefixes the zero report ID. The linked effect uses one
    /// command even though its visible scope includes both strips and the badge.
    pub fn payload(self) -> [u8; 64] {
        effect_payload(0x07, self.fields)
    }

    pub fn effective_brightness(self) -> u8 {
        self.fields[2] * 5
    }

    pub fn effective_speed(self) -> u8 {
        (20 - self.fields[1]) * 5
    }

    pub fn rgb(self) -> [u8; 3] {
        [self.fields[4], self.fields[5], self.fields[6]]
    }
}

impl std::fmt::Display for BreathingPreview {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let [red, green, blue] = self.rgb();
        write!(
            f,
            "Linked Breathing #{red:02X}{green:02X}{blue:02X} · {}, \
             speed {}% (inverse step {}/20) · keybed, both side strips and badge. Leaves per-key override tables untouched. A static key override stayed visible on P1/L1. Persistence after reconnect is unverified.",
            BaseBrightness(self.effective_brightness()), self.effective_speed(), self.fields[1],
        )
    }
}

/// Keyboard V1 waves sampled on the wired ISO model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WaveEffect {
    Wave1,
    Wave2,
}

impl WaveEffect {
    pub fn label(self) -> &'static str {
        match self {
            Self::Wave1 => "Wave #1",
            Self::Wave2 => "Wave #2",
        }
    }
    pub fn preview(
        self,
        rgb: [u8; 3],
        brightness: u8,
        speed: u8,
    ) -> Result<WavePreview, GmmkError> {
        let wire = match self {
            Self::Wave1 => 2,
            Self::Wave2 => 3,
        };
        Ok(WavePreview {
            wave: self,
            fields: effect_fields(wire, rgb, brightness, speed)?,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WavePreview {
    wave: WaveEffect,
    fields: [u8; 7],
}

impl WavePreview {
    pub fn send(self, device: &GmmkDevice) -> Result<(), GmmkError> {
        self.validate_apply().map_err(GmmkError::Coordination)?;
        device.send_feature(&self.keybed_payload())
    }

    pub fn wave(self) -> WaveEffect {
        self.wave
    }
    pub fn rgb(self) -> [u8; 3] {
        [self.fields[4], self.fields[5], self.fields[6]]
    }
    pub fn effective_brightness(self) -> u8 {
        self.fields[2] * 5
    }
    pub fn effective_speed(self) -> u8 {
        (20 - self.fields[1]) * 5
    }
    pub fn keybed_payload(self) -> [u8; 64] {
        effect_payload(7, self.fields)
    }
    pub fn validate_apply(self) -> Result<(), String> {
        match self.wave {
            WaveEffect::Wave1 | WaveEffect::Wave2 => Ok(()),
        }
    }
    pub fn core_payloads(self) -> [[u8; 64]; 2] {
        [self.keybed_payload(), effect_payload(8, self.fields)]
    }
}

impl std::fmt::Display for WavePreview {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let [r, g, b] = self.rgb();
        let observation = match self.wave {
            WaveEffect::Wave1 => {
                "Blue test: keys waved and the side strips blinked blue with Caps Lock."
            }
            WaveEffect::Wave2 => {
                "Green test: keys waved. No unusual Tab or Caps Lock behavior was reported."
            }
        };
        write!(f, "{} #{r:02X}{g:02X}{b:02X} · {} · speed {}%. {observation} One keybed report preserves the override tables. A stayed red through the solid reveal. Badge motion and reconnect persistence are unverified.",
               self.wave.label(), BaseBrightness(self.effective_brightness()), self.effective_speed())
    }
}

/// Single-color CORE patterns. Physical eligibility is checked separately.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PatternEffect {
    SpiralingWave,
    Matrix2,
    Matrix3,
    FastRunWithoutTrace,
    DigitalTimes,
    Kamehemeha,
    Pingpong,
    Surmount,
}

impl PatternEffect {
    pub fn label(self) -> &'static str {
        match self {
            Self::SpiralingWave => "Spiraling Wave",
            Self::Matrix2 => "Matrix 2",
            Self::Matrix3 => "Matrix 3",
            Self::FastRunWithoutTrace => "Fast Run Without Trace",
            Self::DigitalTimes => "Digital Times",
            Self::Kamehemeha => "Kamehemeha",
            Self::Pingpong => "Pingpong",
            Self::Surmount => "Surmount",
        }
    }
    pub fn preview(
        self,
        rgb: [u8; 3],
        brightness: u8,
        speed: u8,
    ) -> Result<PatternPreview, GmmkError> {
        let wire = match self {
            Self::SpiralingWave => 4,
            Self::Matrix2 => 11,
            Self::Matrix3 => 12,
            Self::FastRunWithoutTrace => 10,
            Self::DigitalTimes => 15,
            Self::Kamehemeha => 16,
            Self::Pingpong => 17,
            Self::Surmount if !(1..=100).contains(&speed) => {
                return Err(GmmkError::InvalidEffectRate)
            }
            Self::Surmount => 18,
        };
        Ok(PatternPreview {
            effect: self,
            fields: effect_fields(wire, rgb, brightness, speed)?,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PatternPreview {
    effect: PatternEffect,
    fields: [u8; 7],
}

impl PatternPreview {
    pub fn send(self, device: &GmmkDevice) -> Result<(), GmmkError> {
        self.validate_apply().map_err(GmmkError::Coordination)?;
        device.send_feature(&self.keybed_payload())
    }

    pub fn effect(self) -> PatternEffect {
        self.effect
    }
    pub fn rgb(self) -> [u8; 3] {
        [self.fields[4], self.fields[5], self.fields[6]]
    }
    pub fn effective_brightness(self) -> u8 {
        self.fields[2] * 5
    }
    pub fn effective_speed(self) -> u8 {
        (20 - self.fields[1]) * 5
    }
    pub fn keybed_payload(self) -> [u8; 64] {
        effect_payload(7, self.fields)
    }
    pub fn validate_apply(self) -> Result<(), String> {
        match self.effect {
            PatternEffect::Surmount => Err(
                "Surmount is preview only. Physical Apply is disabled because no repeatable motion or speed response was confirmed.".into(),
            ),
            PatternEffect::SpiralingWave
            | PatternEffect::Matrix2
            | PatternEffect::Matrix3
            | PatternEffect::DigitalTimes
            | PatternEffect::Kamehemeha
            | PatternEffect::FastRunWithoutTrace
            | PatternEffect::Pingpong => Ok(()),
        }
    }
    pub fn core_payloads(self) -> [[u8; 64]; 2] {
        [self.keybed_payload(), effect_payload(8, self.fields)]
    }
}

impl std::fmt::Display for PatternPreview {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let [r, g, b] = self.rgb();
        write!(
            f,
            "{} #{r:02X}{g:02X}{b:02X} · {} · speed {}%. ",
            self.effect.label(),
            BaseBrightness(self.effective_brightness()),
            self.effective_speed()
        )?;
        let observed = match self.effect {
            PatternEffect::Surmount => return f.write_str("Color sample only. No sustained motion was identified at idle or after S. The red A survived the cyan reveal. Trigger and parameter effects are unresolved."),
            PatternEffect::SpiralingWave => "Blue spiral animation confirmed.",
            PatternEffect::Matrix2 => "Green fading spots continued hands-off after S. Caps Lock coincided with multicolor blinking on the side strips.",
            PatternEffect::Matrix3 => "Local dark patches fade and recover on a lit background at idle. The Matrix 2 Caps Lock blinking was not observed.",
            PatternEffect::FastRunWithoutTrace => "Light appeared while typing. Only the red A override remained lit at idle. Wave geometry is approximate. Caps Lock coincided with multicolor blinking on the side strips.",
            PatternEffect::DigitalTimes => "Green spots appeared and faded at idle. The archived fade step changes between encoded speeds 55% and 60%. Caps Lock coincided with multicolor blinking on the side strips.",
            PatternEffect::Kamehemeha => "Orange strokes and a fading burst ran at idle. Caps Lock coincided with multicolor blinking on the side strips.",
            PatternEffect::Pingpong => "A magenta band moved back and forth at idle. The side strips blinked in multiple colors with Caps Lock.",
        };
        write!(f, "{observed} One keybed report preserves the override tables. A stayed red through the solid reveal. Exact strip and badge motion and reconnect persistence remain unverified.")
    }
}

/// CORE Keyboard V1 effects physically sampled on the wired ISO model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReactiveEffect {
    RippleGraff,
    PassWithoutTrace,
}

impl ReactiveEffect {
    pub fn label(self) -> &'static str {
        match self {
            Self::RippleGraff => "Ripple Graff",
            Self::PassWithoutTrace => "Pass Without Trace",
        }
    }

    pub fn preview(
        self,
        rgb: [u8; 3],
        brightness: u8,
        speed: u8,
    ) -> Result<ReactivePreview, GmmkError> {
        let wire = match self {
            Self::RippleGraff => 8,
            Self::PassWithoutTrace => 9,
        };
        Ok(ReactivePreview {
            effect: self,
            fields: effect_fields(wire, rgb, brightness, speed)?,
        })
    }
}

/// Opaque single-color fields for preview and the one-report manual preset operation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReactivePreview {
    effect: ReactiveEffect,
    fields: [u8; 7],
}

impl ReactivePreview {
    pub fn send(self, device: &GmmkDevice) -> Result<(), GmmkError> {
        self.validate_apply().map_err(GmmkError::Coordination)?;
        device.send_feature(&self.keybed_payload())
    }

    pub fn effect(self) -> ReactiveEffect {
        self.effect
    }
    pub fn rgb(self) -> [u8; 3] {
        [self.fields[4], self.fields[5], self.fields[6]]
    }
    pub fn effective_brightness(self) -> u8 {
        self.fields[2] * 5
    }
    pub fn effective_speed(self) -> u8 {
        (20 - self.fields[1]) * 5
    }
    /// One keybed report. No side effect report or override table is needed.
    pub fn keybed_payload(self) -> [u8; 64] {
        effect_payload(7, self.fields)
    }

    pub fn validate_apply(self) -> Result<(), String> {
        match self.effect {
            ReactiveEffect::RippleGraff | ReactiveEffect::PassWithoutTrace => Ok(()),
        }
    }

    pub fn core_payloads(self) -> [[u8; 64]; 2] {
        [self.keybed_payload(), effect_payload(8, self.fields)]
    }
}

impl std::fmt::Display for ReactivePreview {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let [r, g, b] = self.rgb();
        let observation = match self.effect {
            ReactiveEffect::RippleGraff => "Blue test: keys rippled on presses. Side strips flashed multiple colors with Tab.",
            ReactiveEffect::PassWithoutTrace => "Green test: keys reacted to presses. Caps Lock could flash the side strips and sometimes stayed green until pressed again.",
        };
        write!(f, "{} #{r:02X}{g:02X}{b:02X} · {} · speed {}%. {observation} One keybed report preserves the override tables. A stayed red through the solid reveal. Badge behavior and reconnect persistence are unverified.",
            self.effect.label(), BaseBrightness(self.effective_brightness()), self.effective_speed())
    }
}

/// Canonical effect, inverse speed, level, option and RGB for comparison.
pub fn solid_lighting_fields(rgb: [u8; 3], brightness_percent: u8) -> Result<[u8; 7], GmmkError> {
    effect_fields(7, rgb, brightness_percent, 50)
}

pub(crate) fn prepare_solid_lighting_payload(
    command: u8,
    red: u8,
    green: u8,
    blue: u8,
    brightness_percent: u8,
) -> Result<[u8; 64], GmmkError> {
    Ok(effect_payload(
        command,
        solid_lighting_fields([red, green, blue], brightness_percent)?,
    ))
}

fn effect_payload(command: u8, fields: [u8; 7]) -> [u8; 64] {
    let mut payload = [0; 64];
    payload[0] = command;
    payload[1..8].copy_from_slice(&fields);
    payload[8] = calculate_checksum(&payload[..8]);
    payload
}

pub(crate) fn prepare_per_key_lighting_payloads(
    keys: &[PerKeyLighting],
) -> Result<PerKeyLightingPayloads, GmmkError> {
    if keys.is_empty() {
        return Err(GmmkError::EmptyPerKeyLightingSelection);
    }

    let mut colors = [0u8; PER_KEY_LIGHTING_SLOT_COUNT * 3];
    let mut modes = [0u8; PER_KEY_LIGHTING_SLOT_COUNT];

    for key in keys {
        let key_index = usize::from(key.physical_key_id);
        if key_index >= PER_KEY_LIGHTING_SLOT_COUNT {
            return Err(GmmkError::InvalidLightingKey(key.physical_key_id));
        }
        let color_index = key_index * 3;
        colors[color_index..color_index + 3].copy_from_slice(&PerKeyLighting::scale_rgb(
            [key.red, key.green, key.blue],
            key.brightness_percent,
        )?);
        modes[key_index] = if key.breathing { 2 } else { 1 };
    }

    let color_reports = colors
        .chunks(PER_KEY_COLOR_PAGE_SIZE)
        .enumerate()
        .map(|(page, data)| {
            let mut payload = [0u8; 64];
            payload[0] = 12;
            payload[2] = 128;
            payload[3] = 1;
            payload[4] = page as u8;
            payload[7] = calculate_checksum(&payload[0..7]);
            payload[8..8 + data.len()].copy_from_slice(data);
            payload
        })
        .collect();

    let mode_reports = modes
        .chunks(PER_KEY_MODE_PAGE_SIZE)
        .enumerate()
        .map(|(page, data)| {
            let mut payload = [0u8; 64];
            payload[0] = 81;
            payload[1] = page as u8;
            payload[7] = calculate_checksum(&payload[0..7]);
            payload[8..8 + data.len()].copy_from_slice(data);
            payload
        })
        .collect();

    Ok(PerKeyLightingPayloads {
        colors: color_reports,
        modes: mode_reports,
    })
}

fn prepare_clear_per_key_mode_payloads() -> Vec<[u8; 64]> {
    [0u8; PER_KEY_LIGHTING_SLOT_COUNT]
        .chunks(PER_KEY_MODE_PAGE_SIZE)
        .enumerate()
        .map(|(page, data)| {
            let mut payload = [0u8; 64];
            payload[0] = 81;
            payload[1] = page as u8;
            payload[7] = calculate_checksum(&payload[0..7]);
            payload[8..8 + data.len()].copy_from_slice(data);
            payload
        })
        .collect()
}

impl GmmkDevice {
    /// The keybed report changed all visible zones on E3F0. It preserves
    /// override pages, so existing static keys may mask the new base.
    pub fn set_keybed_lighting(
        &self,
        red: u8,
        green: u8,
        blue: u8,
        brightness: u8,
    ) -> Result<(), GmmkError> {
        self.send_feature(&prepare_solid_lighting_payload(
            7, red, green, blue, brightness,
        )?)
    }

    pub fn set_side_lighting(
        &self,
        red: u8,
        green: u8,
        blue: u8,
        brightness: u8,
    ) -> Result<(), GmmkError> {
        self.send_feature(&prepare_solid_lighting_payload(
            8, red, green, blue, brightness,
        )?)
    }

    /// Set CORE's static single-color effect on both the keybed and side LEDs.
    pub fn set_solid_lighting(
        &self,
        red: u8,
        green: u8,
        blue: u8,
        brightness_percent: u8,
    ) -> Result<(), GmmkError> {
        // Validate and prepare both reports before changing device state.
        let keybed = prepare_solid_lighting_payload(7, red, green, blue, brightness_percent)?;
        let side_leds = prepare_solid_lighting_payload(8, red, green, blue, brightness_percent)?;

        // A global color must apply to every key, including keys that previously
        // had CORE per-key mode enabled.
        for payload in prepare_clear_per_key_mode_payloads() {
            self.send_feature_with_delay(&payload, 100)?;
        }
        self.send_feature(&keybed)?;
        self.send_feature(&side_leds)
    }

    /// Apply a complete CORE per-key lighting state. Selected slots use steady (1) or shared breathing (2);
    /// every other slot uses mode 0 and continues showing the global effect.
    pub fn set_per_key_lighting(&self, keys: &[PerKeyLighting]) -> Result<(), GmmkError> {
        let payloads = prepare_per_key_lighting_payloads(keys)?;

        // CORE lets the previous lighting write settle before its paged update.
        thread::sleep(Duration::from_millis(750));
        for payload in payloads.colors {
            self.send_feature_with_delay(&payload, 150)?;
        }
        for payload in payloads.modes {
            self.send_feature_with_delay(&payload, 100)?;
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn override_pages_expose_new_rgb_before_new_modes_and_clear_also_requests_storage() {
        // Model the RFv200 handoffs at 9478 and 942c against the actual host
        // reports. A request can coalesce. This is not a physical erase count.
        let keys = [9, 84, 125].map(|physical_key_id| PerKeyLighting {
            physical_key_id,
            breathing: true,
            red: physical_key_id,
            green: 0,
            blue: 255,
            brightness_percent: 100,
        });
        let table = prepare_per_key_lighting_payloads(&keys).unwrap();
        let clear = prepare_clear_per_key_mode_payloads();
        let mut staging = [0xff; 504];
        let mut rgb = [0; 378];
        let mut modes = [1; 126]; // previously steady
        let mut snapshots = Vec::new();
        for (index, report) in table
            .colors
            .iter()
            .chain(&table.modes)
            .chain(&clear)
            .enumerate()
        {
            let page = match report[0] {
                0x0c => report[4],
                0x51 => report[1],
                _ => panic!("unexpected override command"),
            };
            let start = usize::from(page) * 56;
            staging[start..start + 56].copy_from_slice(&report[8..]);
            match (report[0], page) {
                (0x0c, 6) => rgb.copy_from_slice(&staging[..378]),
                (0x51, 2) => modes.copy_from_slice(&staging[..126]),
                _ => continue,
            }
            snapshots.push((index, rgb, modes));
        }
        let mut expected = [0; 378];
        let mut breathing = [0; 126];
        for key in keys {
            let slot = usize::from(key.physical_key_id);
            expected[3 * slot..3 * slot + 3].copy_from_slice(&[key.red, 0, 255]);
            breathing[slot] = 2;
        }
        assert_eq!(
            snapshots,
            [
                (6, expected, [1; 126]),
                (11, expected, breathing),
                (14, expected, [0; 126]),
            ]
        );
    }

    #[test]
    fn override_witness_matches_the_confirmed_mode_only_delta() {
        let keys = [
            (9, [255, 0, 0], 100),
            (15, [0, 0, 255], 100),
            (21, [0, 0, 255], 25),
            (27, [0, 255, 0], 100),
            (84, [255, 96, 0], 100),
        ]
        .map(
            |(physical_key_id, [red, green, blue], brightness_percent)| PerKeyLighting {
                physical_key_id,
                breathing: false,
                red,
                green,
                blue,
                brightness_percent,
            },
        );
        let table = prepare_per_key_lighting_payloads(&keys).unwrap();
        assert_eq!((table.colors.len(), table.modes.len()), (9, 3));
        let rgb: Vec<_> = table
            .colors
            .iter()
            .flat_map(|page| &page[8..])
            .copied()
            .collect();
        for (slot, peak) in [
            (9, [255, 0, 0]),
            (15, [0, 0, 255]),
            (21, [0, 0, 64]),
            (27, [0, 255, 0]),
            (84, [255, 96, 0]),
        ] {
            assert_eq!(rgb[3 * slot..3 * slot + 3], peak);
        }
        let mut mixed = table.modes.clone();
        for (i, page) in mixed.iter_mut().enumerate() {
            assert_eq!(page[..8], [0x51, i as u8, 0, 0, 0, 0, 0, 0xae - i as u8]);
            assert!(page[8..].iter().all(|&mode| mode <= 1));
        }
        for (page, offset) in [(0, 23), (0, 29), (0, 35), (1, 36)] {
            assert_eq!(mixed[page][offset], 1);
            mixed[page][offset] = 2;
        }
        for (i, mode) in mixed.iter().flat_map(|p| &p[8..]).enumerate() {
            assert_eq!(
                *mode,
                match i {
                    9 => 1,
                    15 | 21 | 27 | 84 => 2,
                    _ => 0,
                }
            );
        }
        assert_eq!(mixed[2], table.modes[2]);
        let actual = prepare_per_key_lighting_payloads(&keys.map(|mut key| {
            key.breathing = key.physical_key_id != 9;
            key
        }))
        .unwrap();
        assert_eq!(actual.colors, table.colors);
        assert_eq!(actual.modes, mixed);
    }

    #[test]
    fn monotonic_edits_and_raw_core_levels_follow_the_archived_gain_table() {
        let gains = [
            0, 10, 15, 20, 25, 30, 35, 40, 45, 50, 55, 60, 65, 70, 75, 80, 85, 90, 95, 100, 71,
        ];
        for request in 0..=100 {
            let raw = BaseBrightness::from_core(request).unwrap();
            assert_eq!(raw.core_percent(), request);
            assert_eq!(raw.gain(), gains[usize::from(request.div_ceil(5))]);
            let mapped = BaseBrightness::from_gain(request).unwrap();
            let level = gains[..20].iter().position(|&g| g >= request).unwrap();
            assert_eq!(usize::from(mapped.level()), level);
            assert_eq!(mapped.gain(), gains[level]);
            assert_eq!(mapped.core_percent(), mapped.level() * 5);
            let report =
                prepare_solid_lighting_payload(7, 0, 203, 255, mapped.core_percent()).unwrap();
            assert_eq!(report[3], mapped.level());
        }
        for invalid in [101, 255] {
            assert!(BaseBrightness::from_core(invalid).is_err());
            assert!(BaseBrightness::from_gain(invalid).is_err());
        }
    }

    #[test]
    fn zero_base_does_not_encode_off_or_touch_overrides() {
        let acid = PaletteEffect::AcidMode.preview(0, 100).unwrap();
        let wave = WaveEffect::Wave1.preview([0, 203, 255], 0, 100).unwrap();
        let ripple = ReactiveEffect::RippleGraff
            .preview([0, 203, 255], 0, 100)
            .unwrap();
        for (id, p) in [
            (5, acid.keybed_payload()),
            (2, wave.keybed_payload()),
            (8, ripple.keybed_payload()),
        ] {
            assert_eq!(p[..4], [7, id, 0, 0]);
            assert_ne!(p, BuiltinPreview::off().keybed_payload());
        }
    }

    #[test]
    fn catalogue_keybed_reports_match_the_journals_and_surmount_stays_blocked() {
        let off = BuiltinPreview::off();
        assert_eq!(off.effective_parameters(), None);
        let mut dark = [0; 64];
        dark[..9].copy_from_slice(&[7, 0, 10, 12, 8, 255, 0, 0, 0xdb]);
        off.validate_apply().unwrap();
        assert_eq!(off.keybed_payload(), dark);
        assert_eq!(off.core_payloads()[0], dark);
        for (palette, wire, sums) in [
            (PaletteEffect::GloriousMode, 1, [0xe2, 0xd7, 0xcd]),
            (PaletteEffect::AcidMode, 5, [0xde, 0xd3, 0xc9]),
            (PaletteEffect::Rainbow, 13, [0xd6, 0xcb, 0xc1]),
            (PaletteEffect::HeartbeatSensor, 14, [0xd5, 0xca, 0xc0]),
        ] {
            for ((brightness, speed, inverse, level), sum) in
                [(41, 74, 5, 9), (100, 75, 5, 20), (100, 25, 15, 20)]
                    .into_iter()
                    .zip(sums)
            {
                let setting = palette.preview(brightness, speed).unwrap();
                setting.validate_apply().unwrap();
                assert_eq!(setting.keybed_payload(), setting.core_payloads()[0]);
                assert_eq!(
                    setting.effective_parameters(),
                    Some((level * 5, (20 - inverse) * 5))
                );
                for (command, payload) in [7, 8].into_iter().zip(setting.core_payloads()) {
                    let mut expected = [0; 64];
                    expected[..9].copy_from_slice(&[
                        command,
                        wire,
                        inverse,
                        level,
                        8,
                        255,
                        0,
                        0,
                        sum - (command - 7),
                    ]);
                    assert_eq!(payload, expected);
                }
            }
            assert_eq!(
                palette.preview(0, 1).unwrap().effective_parameters(),
                Some((0, 5))
            );
            for (brightness, speed) in [(0, 0), (101, 1), (100, 101)] {
                assert!(palette.preview(brightness, speed).is_err());
            }
        }
        let surmount = PatternEffect::Surmount;
        assert!(surmount.preview([0; 3], 50, 0).is_err());
        for (brightness, speed, inverse, level, sum) in [
            (41, 74, 5, 9, 0x8a),
            (100, 75, 5, 20, 0x7f),
            (100, 25, 15, 20, 0x75),
        ] {
            let setting = surmount.preview([18, 52, 255], brightness, speed).unwrap();
            let mut expected = [0; 64];
            expected[..9].copy_from_slice(&[7, 18, inverse, level, 9, 18, 52, 255, sum]);
            assert_eq!(setting.keybed_payload(), expected);
            assert!(setting.validate_apply().is_err());
        }
    }

    #[test]
    fn all_requested_percentages_preserve_framing_and_effect_specific_limits() {
        let rgb = [0x12, 0x34, 0xff];
        for brightness in 0u8..=100 {
            for speed in 0u8..=100 {
                let level = (0u8..=20).find(|step| step * 5 >= brightness).unwrap();
                let rate = (0u8..=20).find(|step| step * 5 >= speed).unwrap();
                let check = |id, [key, side]: [[u8; 64]; 2], allowed| {
                    let chromatic = matches!(id, 1 | 5 | 13 | 14);
                    let [r, g, b] = if chromatic { [255, 0, 0] } else { rgb };
                    let mode = if chromatic { 8 } else { 9 };
                    assert_eq!(&key[..8], &[7, id, 20 - rate, level, mode, r, g, b]);
                    assert_eq!(side[0], 8);
                    assert_eq!(&side[1..8], &key[1..8]);
                    for p in [key, side] {
                        assert_eq!(p[..9].iter().copied().fold(0u8, u8::wrapping_add), 0xff);
                        assert_eq!(&p[9..], &[0; 55]);
                    }
                    assert_eq!(allowed, id != 18, "id {id} at {brightness}/{speed}");
                };
                for (id, effect) in [
                    (1, PaletteEffect::GloriousMode),
                    (5, PaletteEffect::AcidMode),
                    (13, PaletteEffect::Rainbow),
                    (14, PaletteEffect::HeartbeatSensor),
                ] {
                    let result = effect.preview(brightness, speed);
                    if speed == 0 {
                        assert!(result.is_err());
                        continue;
                    }
                    let e = result.unwrap();
                    check(id, e.core_payloads(), e.validate_apply().is_ok());
                }
                for (id, effect) in [(2, WaveEffect::Wave1), (3, WaveEffect::Wave2)] {
                    let e = effect.preview(rgb, brightness, speed).unwrap();
                    check(id, e.core_payloads(), e.validate_apply().is_ok());
                }
                for (id, effect) in [
                    (8, ReactiveEffect::RippleGraff),
                    (9, ReactiveEffect::PassWithoutTrace),
                ] {
                    let e = effect.preview(rgb, brightness, speed).unwrap();
                    check(id, e.core_payloads(), e.validate_apply().is_ok());
                }
                for (id, effect) in [
                    (4, PatternEffect::SpiralingWave),
                    (10, PatternEffect::FastRunWithoutTrace),
                    (11, PatternEffect::Matrix2),
                    (12, PatternEffect::Matrix3),
                    (15, PatternEffect::DigitalTimes),
                    (16, PatternEffect::Kamehemeha),
                    (17, PatternEffect::Pingpong),
                    (18, PatternEffect::Surmount),
                ] {
                    let result = effect.preview(rgb, brightness, speed);
                    if id == 18 && speed == 0 {
                        assert!(result.is_err());
                        continue;
                    }
                    let e = result.unwrap();
                    check(id, e.core_payloads(), e.validate_apply().is_ok());
                }
            }
        }
    }

    #[test]
    fn archived_pattern_fields_and_checksums_match_both_zone_prefixes() {
        for (effect, wire, sum) in [
            (PatternEffect::SpiralingWave, 4, 0x98),
            (PatternEffect::Matrix2, 11, 0x91),
            (PatternEffect::Matrix3, 12, 0x90),
            (PatternEffect::FastRunWithoutTrace, 10, 0x92),
            (PatternEffect::DigitalTimes, 15, 0x8d),
            (PatternEffect::Kamehemeha, 16, 0x8c),
            (PatternEffect::Pingpong, 17, 0x8b),
        ] {
            let rgb = [0x12, 0x34, 0xff];
            let setting = effect.preview(rgb, 41, 74).unwrap();
            assert_eq!(
                (setting.effective_brightness(), setting.effective_speed()),
                (45, 75)
            );
            for ((command, checksum), payload) in [(7, sum), (8, sum - 1)]
                .into_iter()
                .zip(setting.core_payloads())
            {
                let mut expected = [0; 64];
                expected[..9]
                    .copy_from_slice(&[command, wire, 5, 9, 9, 0x12, 0x34, 0xff, checksum]);
                assert_eq!(payload, expected);
            }
            assert!(effect.preview(rgb, 101, 0).is_err());
            assert!(effect.preview(rgb, 0, 101).is_err());
        }
    }

    #[test]
    fn wave_previews_match_both_core_prefixes_and_reject_invalid_parameters() {
        for (wave, wire, key_sum) in [(WaveEffect::Wave1, 2, 0x9a), (WaveEffect::Wave2, 3, 0x99)] {
            let blue = [0x12, 0x34, 0xff];
            let preview = wave.preview(blue, 41, 74).unwrap();
            assert_eq!(preview.rgb(), blue);
            assert_eq!(
                (preview.effective_brightness(), preview.effective_speed()),
                (45, 75)
            );
            for ((cmd, checksum), actual) in [(7, key_sum), (8, key_sum - 1)]
                .into_iter()
                .zip(preview.core_payloads())
            {
                let mut expected = [0; 64];
                expected[..9].copy_from_slice(&[cmd, wire, 5, 9, 9, 0x12, 0x34, 0xff, checksum]);
                assert_eq!(actual, expected);
            }
            for (brightness, speed, steps) in [(0, 100, [0, 0]), (100, 0, [20, 20])] {
                assert_eq!(
                    wave.preview(blue, brightness, speed)
                        .unwrap()
                        .core_payloads()[0][2..4],
                    steps
                );
            }
            assert!(wave.preview(blue, 101, 50).is_err());
            assert!(wave.preview(blue, 50, 101).is_err());
        }
    }

    #[test]
    fn sampled_patterns_match_the_journaled_keybed_reports() {
        for (effect, wire, rgb, sums) in [
            (
                PatternEffect::SpiralingWave,
                4,
                [0x12, 0x34, 0xff],
                [0x98, 0x8d, 0x83],
            ),
            (
                PatternEffect::FastRunWithoutTrace,
                10,
                [18, 52, 255],
                [0x92, 0x87, 0x7d],
            ),
            (PatternEffect::Matrix2, 11, [0, 0xff, 0], [0xd7, 0xcc, 0xc2]),
            (
                PatternEffect::Matrix3,
                12,
                [0xff, 0x60, 0],
                [0x76, 0x6b, 0x61],
            ),
            (
                PatternEffect::DigitalTimes,
                15,
                [0, 255, 0],
                [0xd3, 0xc8, 0xbe],
            ),
            (
                PatternEffect::Kamehemeha,
                16,
                [255, 96, 0],
                [0x72, 0x67, 0x5d],
            ),
            (
                PatternEffect::Pingpong,
                17,
                [255, 0, 255],
                [0xd2, 0xc7, 0xbd],
            ),
        ] {
            for ((brightness, speed, inverse, level), sum) in
                [(41, 74, 5, 9), (100, 75, 5, 20), (100, 25, 15, 20)]
                    .into_iter()
                    .zip(sums)
            {
                let setting = effect.preview(rgb, brightness, speed).unwrap();
                setting.validate_apply().unwrap();
                let mut expected = [0; 64];
                expected[..9]
                    .copy_from_slice(&[7, wire, inverse, level, 9, rgb[0], rgb[1], rgb[2], sum]);
                assert_eq!(setting.keybed_payload(), expected);
            }
            assert!(effect
                .preview(rgb, 45, 25)
                .unwrap()
                .validate_apply()
                .is_ok());
        }
    }

    #[test]
    fn wave_apply_reproduces_the_six_journaled_effect_reports() {
        for (wave, wire, rgb, sums) in [
            (WaveEffect::Wave1, 2, [0x12, 0x34, 0xff], [0x9a, 0x8f, 0x85]),
            (WaveEffect::Wave2, 3, [0, 0xff, 0], [0xdf, 0xd4, 0xca]),
        ] {
            for ((brightness, speed, inverse, level), sum) in
                [(41, 74, 5, 9), (100, 75, 5, 20), (100, 25, 15, 20)]
                    .into_iter()
                    .zip(sums)
            {
                let setting = wave.preview(rgb, brightness, speed).unwrap();
                setting.validate_apply().unwrap();
                let mut expected = [0; 64];
                expected[..9]
                    .copy_from_slice(&[7, wire, inverse, level, 9, rgb[0], rgb[1], rgb[2], sum]);
                assert_eq!(setting.keybed_payload(), expected);
            }
            for (brightness, speed) in [(0, 75), (45, 25), (100, 0), (100, 100)] {
                assert!(wave
                    .preview(rgb, brightness, speed)
                    .unwrap()
                    .validate_apply()
                    .is_ok());
            }
        }
    }

    #[test]
    fn reactive_core_payloads_include_independent_zone_checksums() {
        for (effect, wire, checksums) in [
            (ReactiveEffect::RippleGraff, 8, [0x94, 0x93]),
            (ReactiveEffect::PassWithoutTrace, 9, [0x93, 0x92]),
        ] {
            let preview = effect.preview([0x12, 0x34, 0xff], 41, 74).unwrap();
            assert_eq!(
                (preview.effective_brightness(), preview.effective_speed()),
                (45, 75)
            );
            for ((cmd, check), payload) in [7, 8]
                .into_iter()
                .zip(checksums)
                .zip(preview.core_payloads())
            {
                let mut expected = [0; 64];
                expected[..9].copy_from_slice(&[cmd, wire, 5, 9, 9, 0x12, 0x34, 0xff, check]);
                assert_eq!(payload, expected);
            }
            assert!(effect.preview([0; 3], 101, 0).is_err());
            assert!(effect.preview([0; 3], 0, 101).is_err());
        }
    }

    #[test]
    fn reactive_apply_matches_the_six_journaled_keybed_reports() {
        for (effect, wire, rgb, checksums) in [
            (
                ReactiveEffect::RippleGraff,
                8,
                [0x12, 0x34, 0xff],
                [0x94, 0x89, 0x7f],
            ),
            (
                ReactiveEffect::PassWithoutTrace,
                9,
                [0, 0xff, 0],
                [0xd9, 0xce, 0xc4],
            ),
        ] {
            for ((brightness, speed, level, inverse), checksum) in
                [(45, 75, 9, 5), (100, 75, 20, 5), (100, 25, 20, 15)]
                    .into_iter()
                    .zip(checksums)
            {
                let setting = effect.preview(rgb, brightness, speed).unwrap();
                setting.validate_apply().unwrap();
                let mut expected = [0; 64];
                expected[..9].copy_from_slice(&[
                    7, wire, inverse, level, 9, rgb[0], rgb[1], rgb[2], checksum,
                ]);
                assert_eq!(setting.keybed_payload(), expected);
            }
            for (brightness, speed) in [(0, 75), (45, 25), (100, 0), (100, 100)] {
                assert!(effect
                    .preview(rgb, brightness, speed)
                    .unwrap()
                    .validate_apply()
                    .is_ok());
            }
        }
    }

    #[test]
    fn linked_breathing_matches_the_observed_effect_reports() {
        let blue = [0x12, 0x34, 0xff];
        for (rgb, brightness, speed, inverse_step, brightness_step, checksum) in [
            (blue, 41, 74, 5, 9, 0x96),
            (blue, 100, 50, 10, 20, 0x86),
            ([0, 0xff, 0], 100, 50, 10, 20, 0xcc),
        ] {
            let effect = BreathingPreview::new(rgb, brightness, speed).unwrap();
            let [r, g, b] = rgb;
            let mut captured = [0; 64]; // Transport adds report ID zero.
            captured[..9].copy_from_slice(&[
                7,
                6,
                inverse_step,
                brightness_step,
                9,
                r,
                g,
                b,
                checksum,
            ]);
            assert_eq!(effect.payload(), captured);
        }
    }

    #[test]
    fn breathing_uses_core_keyboard_v1_fields_and_inverse_speed() {
        for (requested, brightness, speed) in [
            (0, 0, 20),
            (1, 1, 19),
            (5, 1, 19),
            (6, 2, 18),
            (50, 10, 10),
            (99, 20, 0),
            (100, 20, 0),
        ] {
            let preview = BreathingPreview::new([12, 34, 56], requested, requested).unwrap();
            assert_eq!(preview.fields, [6, speed, brightness, 9, 12, 34, 56]);
            assert_eq!(preview.effective_brightness(), brightness * 5);
            assert_eq!(preview.effective_speed(), (20 - speed) * 5);
        }
        let preview = BreathingPreview::new([0, 128, 255], 41, 74).unwrap();
        assert_eq!(preview.fields, [6, 5, 9, 9, 0, 128, 255]);
        assert!(BreathingPreview::new([0; 3], 101, 100).is_err());
        assert!(BreathingPreview::new([0; 3], 100, 101).is_err());
    }
}
