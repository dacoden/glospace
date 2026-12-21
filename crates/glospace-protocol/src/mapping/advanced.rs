// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
//! Wired ISO offline proposals. A bank patch explicitly addresses a pair.
//! Mode activation consumes the active pair even with a packed selector.
//! Neither path exposes a transport.
use super::Position;
pub mod dks;
use crate::{calculate_checksum, profile_layer_to_fw_value};
use dks::Dks;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Dks(Dks),
    ModTap { units: u8 },
    Hold,
    Retrigger,
}

impl Mode {
    /// CORE's range, rounded upward in integer arithmetic. Reject rather
    /// than clamp an invalid import. Preserve the request in the editor.
    pub fn mod_tap(ms: u16) -> Option<Self> {
        (10..=1000).contains(&ms).then(|| Self::ModTap {
            units: ms.div_ceil(10) as u8,
        })
    }

    /// RF 3d1c and 3f56/411e. Nominal 2 ms timer, not USB polling ticks.
    pub fn hold_ticks(self) -> Option<u16> {
        match self {
            Self::ModTap {
                units: units @ 1..=100,
            } => Some(u16::from(units) * 5),
            Self::Dks(_) | Self::ModTap { .. } => None,
            Self::Hold | Self::Retrigger => Some(100),
        }
    }

    pub fn activation(self, primary: Position) -> Option<[u8; 64]> {
        if primary.page.bank != 0 {
            return None;
        }
        let mut report = [0; 64];
        report[0] = 0x1a;
        report[1] = profile_layer_to_fw_value(primary.page.profile, primary.page.layer).ok()?;
        report[3] = match self {
            Self::Dks(dks) => {
                dks.encode(&mut report)?;
                2
            }
            Self::ModTap { units } => {
                self.hold_ticks()?;
                report[16] = units;
                3
            }
            Self::Hold => 4,
            Self::Retrigger => 5,
        };
        report[6] = primary.slot();
        report[7] = calculate_checksum(&report[..7]);
        Some(report)
    }

    /// Decodes a canonical host proposal only. No HE readback inferred.
    pub fn decode(primary: Position, report: &[u8; 64]) -> Option<Self> {
        let mode = match report[3] {
            2 => Self::Dks(Dks::decode(report)),
            3 => Self::ModTap { units: report[16] },
            4 => Self::Hold,
            5 => Self::Retrigger,
            _ => return None,
        };
        (mode.activation(primary)? == *report).then_some(mode)
    }
}

/// Keep all four records even when some have no defined role in this mode.
/// Unknown snapshots must remain intact, never reconstructed from one binding.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Bundle {
    pub banks: [[u8; 4]; 4],
    pub mode: Mode,
}

impl Bundle {
    /// CORE skips absent DKS stages. Mod Tap and Toggle explicitly zero
    /// both auxiliary records. Stored bytes on omitted banks must survive.
    pub fn patches(&self) -> impl Iterator<Item = (u8, [u8; 4])> + '_ {
        self.banks.iter().enumerate().filter_map(|(i, &record)| {
            if matches!(self.mode, Mode::Dks(dks) if dks.phases[i] == 0) {
                None
            } else {
                Some((i as u8, record))
            }
        })
    }

    pub fn preview(self, primary: Position) -> Option<Vec<[u8; 64]>> {
        let activation = self.mode.activation(primary)?;
        let mut reports = Vec::with_capacity(5);
        for (i, record) in self.patches() {
            reports.push(primary.in_bank(i)?.patch_preview(record));
        }
        reports.push(activation);
        Some(reports)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_reports_effective_thresholds_and_malformed_selectors() {
        let p = Position::new(1, 2, 0, 9).unwrap();
        for ms in 0..=u16::MAX {
            let mode = Mode::mod_tap(ms);
            if !(10..=1000).contains(&ms) {
                assert!(mode.is_none());
                continue;
            }
            let mode = mode.unwrap();
            let r = mode.activation(p).unwrap();
            assert_eq!(r[..8], [26, 33, 0, 3, 0, 0, 9, 184]);
            assert_eq!(u16::from(r[16]), ms.div_ceil(10));
            assert_eq!(mode.hold_ticks(), Some(ms.div_ceil(10) * 5));
            assert_eq!(Mode::decode(p, &r), Some(mode));
        }
        for units in [0, 101, 255] {
            assert!(Mode::ModTap { units }.activation(p).is_none());
        }
        for (mode, code) in [(Mode::Hold, 4), (Mode::Retrigger, 5)] {
            let b = Bundle {
                banks: [[0, 0, 6, 0], [0, 0, 4, 0], [0; 4], [0; 4]],
                mode,
            };
            let mut r = b.preview(p).unwrap();
            for (i, record) in b.banks.iter().enumerate() {
                assert_eq!(r[i][..5], [19, 1, 9, 2, i as u8]);
                assert_eq!(r[i][8..12], *record);
            }
            assert_eq!(r[4][3], code);
            assert_eq!(Mode::decode(p, &r[4]), Some(mode));
            assert!(Mode::decode(Position::new(1, 1, 0, 9).unwrap(), &r[4]).is_none());
            assert!(b.preview(p.in_bank(1).unwrap()).is_none());
            for offset in [0, 1, 2, 4, 5, 6, 7, 9, 16, 25, 63] {
                r[4][offset] ^= 1;
                assert!(Mode::decode(p, &r[4]).is_none());
                r[4][offset] ^= 1;
            }
        }
    }
}

#[cfg(test)]
mod transitions;
