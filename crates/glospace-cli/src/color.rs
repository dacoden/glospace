// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
use std::str::FromStr;

#[derive(Clone, Copy)]
pub(crate) struct RgbColor {
    pub(crate) red: u8,
    pub(crate) green: u8,
    pub(crate) blue: u8,
}

#[derive(Clone, Copy)]
pub(crate) struct PerKeyColorSpec {
    pub(crate) physical_key_id: u8,
    pub(crate) color: RgbColor,
    pub(crate) brightness: u8,
}

pub(crate) fn parse_rgb_color(value: &str) -> Result<RgbColor, String> {
    let hex = value.strip_prefix('#').unwrap_or(value);
    if hex.len() != 6 {
        return Err("expected exactly six hexadecimal digits, for example #FFFF00".to_owned());
    }

    let parsed = u32::from_str_radix(hex, 16)
        .map_err(|_| "expected exactly six hexadecimal digits, for example #FFFF00".to_owned())?;

    Ok(RgbColor {
        red: ((parsed >> 16) & 0xFF) as u8,
        green: ((parsed >> 8) & 0xFF) as u8,
        blue: (parsed & 0xFF) as u8,
    })
}

impl FromStr for PerKeyColorSpec {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let mut fields = value.split(':');
        let physical_key_id = fields
            .next()
            .ok_or_else(|| "expected ID:HEX:BRIGHTNESS".to_owned())?
            .parse::<u8>()
            .map_err(|_| "key ID must be an integer from 0 to 167".to_owned())?;
        if physical_key_id > 167 {
            return Err("key ID must be an integer from 0 to 167".to_owned());
        }
        let color = parse_rgb_color(
            fields
                .next()
                .ok_or_else(|| "expected ID:HEX:BRIGHTNESS".to_owned())?,
        )?;
        let brightness = fields
            .next()
            .ok_or_else(|| "expected ID:HEX:BRIGHTNESS".to_owned())?
            .parse::<u8>()
            .map_err(|_| "brightness must be an integer from 0 to 100".to_owned())?;
        if brightness > 100 {
            return Err("brightness must be an integer from 0 to 100".to_owned());
        }
        if fields.next().is_some() {
            return Err("expected ID:HEX:BRIGHTNESS".to_owned());
        }

        Ok(Self {
            physical_key_id,
            color,
            brightness,
        })
    }
}
