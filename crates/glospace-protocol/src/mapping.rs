// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
//! Offline 342d:e3f0 mapping records. Payloads exclude the leading zero report ID.
//! No transport methods. In particular, a page reply has no echoed address.
use crate::{calculate_checksum, validate_layer, validate_profile};
pub mod advanced;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct Page {
    profile: u8,
    layer: u8,
    bank: u8,
    number: u8,
}

impl Page {
    pub fn new(profile: u8, layer: u8, bank: u8, number: u8) -> Option<Self> {
        (validate_profile(profile).is_ok()
            && validate_layer(layer).is_ok()
            && bank < 4
            && number < 8)
            .then_some(Self {
                profile,
                layer,
                bank,
                number,
            })
    }

    pub fn read_request(self) -> [u8; 64] {
        self.header(0x89, self.number)
    }

    fn header(self, opcode: u8, index: u8) -> [u8; 64] {
        let mut bytes = [0; 64];
        bytes[..5].copy_from_slice(&[opcode, self.profile, index, self.layer, self.bank]);
        bytes[7] = calculate_checksum(&bytes[..7]);
        bytes
    }

    /// Logical RF storage address. Never a physical flash offset.
    pub fn address(self) -> u32 {
        0x0102_81c0
            + 0x1800 * u32::from(self.profile)
            + 0x800 * u32::from(self.layer)
            + 0x200 * u32::from(self.bank)
            + 64 * u32::from(self.number)
    }
}

/// One four-byte position within a 64-byte page. The logical rewrite group
/// spans eight records. Neither size bounds erase or startup recovery.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Position {
    pub page: Page,
    slot: u8,
}
impl Position {
    pub fn new(profile: u8, layer: u8, bank: u8, slot: u8) -> Option<Self> {
        // Only the 75% matrix. The core further restricts this to known switches.
        if slot >= 90 {
            return None;
        }
        Some(Self {
            page: Page::new(profile, layer, bank, slot / 16)?,
            slot,
        })
    }

    pub fn in_bank(self, bank: u8) -> Option<Self> {
        Self::new(self.page.profile, self.page.layer, bank, self.slot)
    }
    pub fn slot(self) -> u8 {
        self.slot
    }

    pub fn byte_offset(self) -> usize {
        usize::from(self.slot % 16) * 4
    }

    pub fn patch_preview(self, action: [u8; 4]) -> [u8; 64] {
        let mut bytes = self.page.header(0x13, self.slot);
        bytes[8..12].copy_from_slice(&action);
        bytes
    }

    /// The caller supplies the page association. Exact length checks framing
    /// only and cannot establish freshness, identity or the requested bank.
    pub fn record(self, payload: &[u8]) -> Option<[u8; 4]> {
        let bytes: &[u8; 64] = payload.try_into().ok()?;
        bytes[self.byte_offset()..][..4].try_into().ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn header_checksums_exclude_action_and_use_separate_indices() {
        let key = Position::new(1, 2, 0, 78).unwrap();
        let write = key.patch_preview([0, 224, 4, 0]);
        assert_eq!(&write[..12], &[19, 1, 78, 2, 0, 0, 0, 155, 0, 224, 4, 0]);
        assert_eq!(&write[12..], &[0; 52]);
        assert_eq!(&key.page.read_request()[..8], &[137, 1, 4, 2, 0, 0, 0, 111]);
        assert_eq!(key.page.address(), 0x0102_aac0);
        assert_eq!(key.byte_offset(), 56);
        assert!(Page::new(3, 0, 0, 0).is_none());
        assert!(Page::new(0, 3, 0, 0).is_none());
        assert!(Page::new(0, 0, 4, 0).is_none());
        assert!(Page::new(0, 0, 0, 8).is_none());
        assert!(Position::new(0, 0, 0, 90).is_none());
    }

    #[test]
    fn a_page_request_can_retarget_a_still_pending_f4_group() {
        // Conditional RF reconstruction only. No physical write qualification.
        // 92ca stages p/l/bank/slot. 8e60 reuses three of these fields.
        // Model the interleaving, without assuming when it can occur.
        let f4 = Position::new(0, 0, 0, 30).unwrap();
        let write = f4.patch_preview([0, 0, 0x3c, 0]);
        let mut descriptor = [0u8; 8];
        descriptor[3] = write[1];
        descriptor[7] = write[2];
        descriptor[6] = write[3];
        descriptor[4] = write[4];
        let group = |d: &[u8; 8]| {
            0x0102_81c0u32
                + u32::from(d[3]) * 0x1800
                + u32::from(d[6]) * 0x800
                + u32::from(d[4]) * 0x200
                + u32::from(d[7] / 8) * 32
        };
        let original = group(&descriptor);
        assert_eq!(original, 0x0102_8220);
        assert_eq!(original + 24, f4.page.address() + f4.byte_offset() as u32);
        for p in 0..3 {
            for l in 0..3 {
                for bank in 0..4 {
                    let page = Page::new(p, l, bank, 1).unwrap();
                    let read = page.read_request();
                    descriptor[3] = read[1];
                    descriptor[5] = read[2];
                    descriptor[6] = read[3];
                    descriptor[4] = read[4];
                    assert_eq!(descriptor[7], 30);
                    assert_eq!(group(&descriptor), page.address() + 32);
                    assert_eq!(group(&descriptor) == original, page == f4.page);
                }
            }
        }
    }

    #[test]
    fn f4_is_inside_the_same_startup_check_as_every_mapping_and_macro() {
        // RF 81ae checks 0x3d3 logical groups. A nonzero predicate can
        // enter 7fb4. This says nothing about which groups share a sector.
        use crate::macros;
        let start = 0x0102_8000;
        let end = start + 0x3d3 * 32;
        let f4 = Position::new(0, 0, 0, 30).unwrap();
        let record = f4.page.address() + f4.byte_offset() as u32;
        assert_eq!((record - start) / 32, 17);
        assert_eq!(record % 32, 24);

        let mut next = start + 14 * 32; // settings
        for pair in 0..9 {
            for bank in 0..4 {
                for page in 0..8 {
                    let p = Page::new(pair / 3, pair % 3, bank, page).unwrap();
                    assert_eq!(p.address(), next);
                    next += 64;
                }
            }
        }
        assert_eq!(next, macros::BASE);
        next += u32::from(macros::SLOTS) * macros::STRIDE as u32;
        assert_eq!(next, 0x0102_f1c0);
        next += 4 * 512 + 5 * 32; // alternate tables and opaque tail
        assert_eq!(next, end);
        assert_eq!(end + 45 * 32, 0x0103_0000); // initialized beyond check
    }

    #[test]
    fn sector_reconstruction_exposes_neighbors_before_the_replacement() {
        // RF 1004c. Supply every possible translated offset, never guess
        // a ROM translation. Only model successful snapshots and erase.
        const SECTOR: usize = 4096;
        let original = std::array::from_fn::<_, { 2 * SECTOR }, _>(|i| (i % 251) as u8);
        for offset in 0..SECTOR {
            let mut raw = original;
            let mut remaining = 36;
            let mut start = offset;
            let mut pages = 0;
            for sector in raw.as_chunks_mut::<SECTOR>().0 {
                let mut snapshot = *sector;
                let n = remaining.min(SECTOR - start);
                snapshot[start..start + n].fill(0xff);
                sector.fill(0xff);
                // Losing the reconstruction here would lose neighbors.
                assert_ne!(*sector, snapshot);
                for (dst, src) in sector
                    .as_chunks_mut::<256>()
                    .0
                    .iter_mut()
                    .zip(snapshot.as_chunks::<256>().0)
                {
                    dst.copy_from_slice(src);
                }
                pages += 1;
                remaining -= n;
                if remaining == 0 {
                    break;
                }
                start = 0;
            }
            assert_eq!(pages, if offset > 0xfdc { 2 } else { 1 });
            assert_eq!(raw[..offset], original[..offset]);
            assert_eq!(raw[offset..offset + 36], [0xff; 36]);
            assert_eq!(raw[offset + 36..], original[offset + 36..]);
        }
    }

    #[test]
    fn distinct_pages_and_no_partial_or_prefixed_records() {
        let mut addresses = std::collections::BTreeSet::new();
        for p in 0..3 {
            for l in 0..3 {
                for b in 0..4 {
                    for n in 0..8 {
                        assert!(addresses.insert(Page::new(p, l, b, n).unwrap().address()));
                    }
                }
            }
        }
        let key = Position::new(2, 1, 3, 15).unwrap();
        let page = std::array::from_fn::<_, 64, _>(|i| i as u8);
        assert_eq!(key.record(&page), Some([60, 61, 62, 63]));
        assert!(key.record(&page[..63]).is_none());
        assert!(key.record(&[0; 65]).is_none());
    }
}

#[cfg(test)]
mod association {
    use super::*;

    // Review fixture only. No transport, response address or write authority.
    const ORDER: [u8; 5] = [0, 1, 0, 2, 1];
    // (matrix position, HID usage). Stock-like contrasts, never defaults.
    const ANCHORS: [[(u8, u8); 3]; 3] = [
        [(9, 0x04), (10, 0x64), (12, 0x3a)],
        [(18, 0x3b), (24, 0x3c), (30, 0x3d)],
        [(32, 0x17), (36, 0x3e), (42, 0x3f)],
    ];

    fn matches_order(replies: &[&[u8]]) -> bool {
        if replies.len() != ORDER.len() {
            return false;
        }
        for (&number, reply) in ORDER.iter().zip(replies) {
            let [0, payload @ ..] = *reply else {
                return false;
            };
            for (slot, usage) in ANCHORS[usize::from(number)] {
                let key = Position::new(0, 0, 0, slot).unwrap();
                if key.page.number != number || key.record(payload) != Some([0, 0, usage, 0]) {
                    return false;
                }
            }
        }
        replies[0] == replies[2]
            && replies[1] == replies[4]
            && replies[0] != replies[1]
            && replies[3] != replies[0]
            && replies[3] != replies[1]
    }

    #[test]
    fn primary_page_contrasts_detect_lag_but_cannot_rule_out_cached_replies() {
        let pages = ORDER.map(|n| Page::new(0, 0, 0, n).unwrap());
        for (page, checksum) in pages.iter().zip([0x76, 0x75, 0x76, 0x74, 0x75]) {
            let body = page.read_request();
            assert_eq!(body[..8], [0x89, 0, page.number, 0, 0, 0, 0, checksum]);
            assert_eq!(body[8..], [0; 56]);
            assert_eq!(page.address(), 0x0102_81c0 + 64 * u32::from(page.number));
        }
        // Build three artificial pages, then replay from cache. A cache
        // indexed by page is indistinguishable from a fresh read here.
        let cache = ANCHORS.map(|anchors| {
            let mut reply = [0; 65];
            for (slot, usage) in anchors {
                reply[3 + usize::from(slot % 16) * 4] = usage;
            }
            reply
        });
        let [a, b, c] = cache.each_ref().map(|p| p.as_slice());
        let sequence = [a, b, a, c, b];
        assert!(matches_order(&sequence));
        let mut changed = cache[1];
        changed[64] ^= 1; // unanchored neighbor
        let mut wrong_id = cache[0];
        wrong_id[0] = 1;
        let mut echo = [0; 65];
        echo[1..].copy_from_slice(&pages[0].read_request());
        let mut stale_profile = [0; 65];
        stale_profile[1] = 0x85;
        for invalid in [
            [a, a, b, a, c],
            [a, b, a, b, a],
            [b, a, b, c, a],
            [a; 5],
            [a, b, a, c, &changed],
            [&wrong_id, b, a, c, b],
            [&echo, b, a, c, b],
            [&stale_profile, a, b, a, c],
            [a, b, a, &c[..64], b],
            [a, b, a, &[0; 65], b],
        ] {
            assert!(!matches_order(&invalid));
        }
        assert!(!matches_order(&sequence[..4]));
    }
}
