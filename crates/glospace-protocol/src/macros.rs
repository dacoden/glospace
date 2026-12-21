// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
//! Offline RF macro framing and storage arithmetic. No device I/O.
use crate::calculate_checksum;
pub const BASE: u32 = 0x0102_c9c0;
pub const SLOTS: u8 = 40;
pub const STRIDE: usize = 256;
pub const PAGE: usize = 56;
pub const MAX_DATA: usize = (STRIDE - 2) / PAGE * PAGE;
pub const MAX_EVENTS: usize = (MAX_DATA - 4) / 2;

/// CORE always advertises 56 bytes even for the final fragment. RF adds
/// two zeros and rounds up, writing staging RAM even beyond those zeros.
pub fn write_extent(bytes: usize) -> Option<usize> {
    if bytes == 0 {
        return None;
    }
    bytes
        .div_ceil(PAGE)
        .checked_mul(PAGE)?
        .checked_add(2)?
        .checked_next_multiple_of(32)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Slot(u8);
impl Slot {
    /// Index zero has existing data in the archived image. An index alone
    /// says nothing about whether the device has a free slot.
    pub fn candidate(id: u8) -> Option<Self> {
        (1..SLOTS).contains(&id).then_some(Self(id))
    }
    pub fn id(self) -> u8 {
        self.0
    }
    pub fn address(self) -> u32 {
        BASE + u32::from(self.0) * STRIDE as u32
    }
    pub fn read_preview(self, page: u8) -> Option<[u8; 64]> {
        (page < 4).then(|| header(0x8b, self.0, page, 0, false))
    }
    pub fn reference(self, mode: u8) -> Option<[u8; 4]> {
        (mode <= 2).then_some([9, mode, self.0, 0])
    }
    pub fn pages(self, stream: &Stream) -> Vec<[u8; 64]> {
        let chunks = stream.0.chunks(PAGE);
        let count = chunks.len();
        chunks
            .enumerate()
            .map(|(i, data)| {
                let mut p = header(0x16, self.0, i as u8, PAGE as u8, i + 1 == count);
                p[8..8 + data.len()].copy_from_slice(data);
                p
            })
            .collect()
    }
}
fn header(cmd: u8, id: u8, page: u8, len: u8, last: bool) -> [u8; 64] {
    let mut p = [0; 64];
    p[..5].copy_from_slice(&[cmd, id, page, len, u8::from(last)]);
    p[7] = calculate_checksum(&p[..7]);
    p
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Event {
    pub code: u8,
    pub press: bool,
    pub delay: u16,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Stream(Vec<u8>);
impl Stream {
    pub fn bytes(&self) -> &[u8] {
        &self.0
    }
    /// Compare only the bytes defined by the packet data and RF terminator.
    /// Alignment padding can contain stale RAM. Never rebuild a slot from this.
    pub fn matches_record(&self, raw: &[u8; STRIDE]) -> bool {
        let n = self.0.len();
        let cleared = n.div_ceil(PAGE) * PAGE + 2;
        raw[..n] == self.0 && raw[n..cleared].iter().all(|&b| b == 0)
    }
    /// Strict subset of RF playback. One iteration, complete press/release
    /// pairs. Long delays use the RF halfword, not CORE's overlapping nibbles.
    pub fn encode(events: &[Event]) -> Result<Self, &'static str> {
        if events.is_empty() || events.len() > MAX_EVENTS {
            return Err("Use 1–110 events");
        }
        let mut bytes = vec![1, 0];
        let mut held = [false; 256];
        for e in events {
            if !matches!(e.code, 4..=97 | 100 | 224..=230 | 240..=244) {
                return Err("Unsupported event");
            }
            if e.delay == 0 {
                return Err("Delays must be at least 1 ms");
            }
            let down = &mut held[e.code as usize];
            if *down == e.press {
                return Err(if e.press {
                    "Repeated press without release"
                } else {
                    "Release without a press"
                });
            }
            *down = e.press;
            bytes.push(e.code);
            let edge = u8::from(e.press) << 7;
            if e.delay <= 127 {
                bytes.push(edge | e.delay as u8);
            } else {
                bytes.push(edge);
                bytes.extend(e.delay.to_le_bytes());
            }
            if bytes.len() + 2 > MAX_DATA {
                return Err("Sequence exceeds four storage pages");
            }
        }
        if held.contains(&true) {
            return Err("Release all held keys and buttons");
        }
        bytes.extend([0, 0]);
        Ok(Self(bytes))
    }

    /// Parse only a canonical logical stream. Never normalize arbitrary slot
    /// contents, padding, branches, other counts or unbalanced captures.
    pub fn decode(data: &[u8]) -> Option<Vec<Event>> {
        if data.len() > MAX_DATA || !data.starts_with(&[1, 0]) {
            return None;
        }
        let mut rest = &data[2..];
        let mut events = vec![];
        while rest != [0, 0] {
            let (&code, next) = rest.split_first()?;
            let (&attr, next) = next.split_first()?;
            rest = next;
            let mut delay = u16::from(attr & 127);
            if delay == 0 {
                delay = u16::from_le_bytes(rest.get(..2)?.try_into().ok()?);
                rest = &rest[2..];
            }
            events.push(Event {
                code,
                press: attr >= 128,
                delay,
            });
        }
        (Self::encode(&events).ok()?.bytes() == data).then_some(events)
    }
}

/// Delay counter loaded by RF in the wired branch for allowed polling codes.
/// This is not a measurement of output timing.
pub fn wired_ticks(delay: u16, rate_hz: u32) -> Option<u32> {
    if delay == 0 {
        return None;
    }
    let multiplier = match rate_hz {
        8000 => 8,
        4000 => 4,
        2000 => 1,
        _ => return None,
    };
    Some(u32::from(delay) * multiplier)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn pair(delay: u16) -> [Event; 2] {
        [true, false].map(|press| Event {
            code: 4,
            press,
            delay,
        })
    }

    #[test]
    fn address_and_rounded_writes_include_stale_padding() {
        assert_eq!(Slot::candidate(39).unwrap().address() + 256, 0x0102_f1c0);
        for id in 0..=255 {
            assert_eq!(Slot::candidate(id).is_some(), (1..=39).contains(&id));
        }
        assert_eq!(write_extent(0), None);
        assert_eq!(write_extent(usize::MAX), None);
        for (size, extent) in [
            (1, 64),
            (56, 64),
            (57, 128),
            (112, 128),
            (113, 192),
            (168, 192),
            (169, 256),
            (224, 256),
            (225, 288),
            (280, 288),
        ] {
            assert_eq!(write_extent(size), Some(extent));
        }
        // Model the archived copies into staging and the rounded RF rewrite,
        // including a sentinel for the region immediately after the final ID.
        for len in 1usize..=280 {
            let mut staging = [0xab; 288];
            let end = len.div_ceil(PAGE) * PAGE;
            staging[..end].fill(0);
            staging[..len].fill(1);
            staging[end..end + 2].fill(0);
            let n = write_extent(len).unwrap();
            let mut storage = [0xcd; 544];
            storage[256..256 + n].copy_from_slice(&staging[..n]);
            assert_eq!(&storage[..256], &[0xcd; 256]);
            assert_eq!(storage[256 + n - 1], 0xab);
            assert_eq!(storage[512..] == [0xcd; 32], len <= 224);
        }
    }

    #[test]
    fn safe_frames_and_unknown_data() {
        let slot = Slot::candidate(3).unwrap();
        assert!(slot.read_preview(4).is_none());
        assert_eq!(slot.reference(2), Some([9, 2, 3, 0]));
        assert!(slot.reference(3).is_none());
        let seq = pair(1).repeat(55);
        let stream = Stream::encode(&seq).unwrap();
        assert_eq!(stream.bytes().len(), 224);
        let pages = slot.pages(&stream);
        assert_eq!(pages.len(), 4);
        for (i, p) in pages.iter().enumerate() {
            assert_eq!(&p[..5], &[22, 3, i as u8, 56, u8::from(i == 3)]);
            assert_eq!(p[..8].iter().copied().fold(0u8, u8::wrapping_add), 255);
            assert_eq!(&p[8..], &stream.bytes()[i * 56..][..56]);
        }
        assert!(Stream::encode(&pair(1).repeat(56)).is_err());
        assert!(Stream::encode(&pair(128).repeat(28)).is_err());
        assert!(Stream::encode(&pair(128).repeat(27)).is_ok());
        let raw = [0xfa; 256];
        assert!(Stream::decode(&raw).is_none());
        assert_eq!(raw, [0xfa; 256]);
        for bad in [
            &[1, 0, 4, 128][..],
            &[1, 0, 4, 129, 0, 0],
            &[1, 0, 250, 1, 0, 0],
            &[0, 0],
            &[1, 0, 4, 129, 4, 1],
        ] {
            assert!(Stream::decode(bad).is_none());
        }
    }

    #[test]
    fn rf_halfwords_not_core_long_delay_aliases() {
        for delay in 1..=u16::MAX {
            let p = pair(delay);
            let stream = Stream::encode(&p).unwrap();
            assert_eq!(stream.bytes().len(), if delay <= 127 { 8 } else { 12 });
            assert_eq!(Stream::decode(stream.bytes()).unwrap(), p);
        }
        assert_eq!(Stream::encode(&pair(500)).unwrap().bytes()[4..6], [244, 1]);
        assert!(Stream::encode(&pair(0)).is_err());
        assert_eq!(wired_ticks(65535, 8000), Some(524280));
        assert_eq!(wired_ticks(30, 2000), Some(30));
        assert_eq!(wired_ticks(1, 4000), Some(4));
        assert_eq!(wired_ticks(1, 1000), None);
    }
}
