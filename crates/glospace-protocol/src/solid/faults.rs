// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
//! Synthetic ordering and logical storage fixtures. No ROM fault distribution
//! or mapping between logical groups and physical sectors is assumed.
use super::{SaveDecision::*, SaveWindow, SharedSolid};
use crate::supervised::PassiveReport::{self, *};
use std::time::{Duration, Instant};

const fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

fn submitted(t: Instant) -> SaveWindow {
    let mut w = SaveWindow::open(t - ms(2000), SaveWindow::QUIET);
    assert_eq!(w.advance(t + ms(999), None), Wait(ms(1)));
    assert_eq!(w.advance(t + ms(1000), None), Submit);
    w.submitted(t + ms(1999), t + ms(2000));
    w
}

#[test]
fn only_one_complete_pair_and_a_quiet_margin_settle_a_save() {
    let t = Instant::now();
    let at = |n| t + ms(n);
    let mut w = submitted(t);
    // Typing neither ends the attempt nor counts as quiet.
    assert_eq!(
        w.advance(at(2010), Some(OtherReport(Some(1)))),
        Wait(ms(1990))
    );
    assert!(matches!(w.advance(at(2100), Some(StatusStart)), Wait(_)));
    assert!(matches!(w.advance(at(5000), Some(StatusEnd)), Wait(_)));
    assert_eq!(w.advance(at(6000), None), Wait(ms(9000)));
    assert_eq!(
        w.advance(at(15_000), Some(OtherReport(Some(1)))),
        Wait(ms(0))
    );
    assert!(matches!(w.advance(at(15_000), None), Settled(_)));
    assert!(matches!(w.advance(at(19_000), None), Stop(_)));

    let unexpected = [
        StatusStart,
        StatusEnd,
        InvalidStatus,
        Profile(0, 0),
        InvalidProfile,
        OtherVendor(4),
    ];
    // Before submission, any event means the keyboard is not idle.
    for report in unexpected {
        let mut w = SaveWindow::open(t, SaveWindow::QUIET);
        assert!(matches!(w.advance(t, Some(report)), Stop(_)));
        assert!(matches!(w.advance(at(1000), None), Stop(_)));
    }
    // Afterwards only the next expected marker continues.
    for (prefix, expected) in [
        (&[][..], Some(StatusStart)),
        (&[StatusStart][..], Some(StatusEnd)),
        (&[StatusStart, StatusEnd][..], None),
    ] {
        for report in unexpected.into_iter().filter(|r| Some(*r) != expected) {
            let mut w = submitted(t);
            for r in prefix {
                assert!(matches!(w.advance(at(2100), Some(*r)), Wait(_)));
            }
            assert!(matches!(w.advance(at(2200), Some(report)), Stop(_)));
            assert!(matches!(w.advance(at(9000), None), Stop(_)));
        }
    }
}

#[test]
fn missing_and_late_markers_never_settle() {
    let t = Instant::now();
    let at = |n| t + ms(n);
    for input in [None, Some(StatusStart), Some(OtherReport(Some(1)))] {
        assert!(matches!(submitted(t).advance(at(4000), input), Stop(_)));
    }
    for input in [None, Some(StatusEnd), Some(OtherReport(None))] {
        let mut w = submitted(t);
        assert!(matches!(w.advance(at(2100), Some(StatusStart)), Wait(_)));
        assert!(matches!(w.advance(at(32_100), input), Stop(_)));
    }
    // No submission without the quiet interval first.
    let mut early = SaveWindow::open(t, SaveWindow::QUIET);
    early.submitted(t, t);
    assert!(matches!(early.advance(t, Some(StatusStart)), Stop(_)));
}

#[test]
fn reader_waits_out_the_window_and_keeps_errors() {
    let t = Instant::now();
    let replay = |w: &mut SaveWindow, script: &[(u64, Option<PassiveReport>)]| {
        let mut script = script.iter();
        w.run(|| match script.next() {
            Some((n, r)) => Ok((t + ms(*n), *r)),
            None => Err("Input lost".into()),
        })
    };
    let mut w = SaveWindow::open(t, SaveWindow::QUIET);
    assert_eq!(replay(&mut w, &[(1000, None), (3000, None)]), Ok(Submit));
    w.submitted(t + ms(3999), t + ms(4000));
    let save = [
        (4100, Some(StatusStart)),
        (5700, Some(StatusEnd)),
        (15_700, None),
    ];
    assert!(matches!(replay(&mut w, &save), Ok(Settled(_))));
    let mut w = submitted(t + ms(2000));
    assert_eq!(replay(&mut w, &save[..2]), Err("Input lost".into()));
    let mut w = submitted(t + ms(2000));
    assert!(replay(&mut w, &save[1..]).is_err());
}

#[test]
fn a_longer_watch_keeps_the_stop_and_earlier_activity_is_never_the_start() {
    let t = Instant::now();
    let at = |n| t + ms(n);
    let open = || {
        let mut w = SaveWindow::open(t, ms(10_000)); // longer than BEFORE
        assert_eq!(w.advance(at(9_999), None), Wait(ms(1)));
        assert_eq!(w.advance(at(10_000), None), Submit);
        w.submitted(at(10_100), at(10_104));
        w
    };
    // The marker may arrive while the transfer is still returning.
    for start in [10_100, 10_102, 10_150] {
        let mut w = open();
        assert!(matches!(w.advance(at(10_050), None), Wait(_)));
        assert!(matches!(w.advance(at(start), Some(StatusStart)), Wait(_)));
        assert!(matches!(w.advance(at(12_900), Some(StatusEnd)), Wait(_)));
        // Quiet for the shortest interval, but still watching.
        assert_eq!(w.advance(at(13_900), None), Wait(ms(9_000)));
        let mut late = open();
        let _ = late.advance(at(start), Some(StatusStart));
        let _ = late.advance(at(12_900), Some(StatusEnd));
        assert!(matches!(
            late.advance(at(20_000), Some(StatusStart)),
            Stop(_)
        ));
        assert!(matches!(w.advance(at(22_900), None), Settled(_)));
    }
    assert!(matches!(
        open().advance(at(10_099), Some(StatusStart)),
        Stop(_)
    ));
}

/// One settings page as the reference rebuilds it: the changed record is left
/// erased, the page is erased, rebuilt upwards in 256-byte pieces and only then
/// receives the record. Assumes contiguous 36-byte records and no hidden
/// controller work. `None` marks a byte whose programming was cut short.
fn cut_during_rebuild(record: usize, step: usize) -> Vec<Option<u8>> {
    let hole = 16 + 36 * record..16 + 36 * (record + 1);
    let mut page = vec![Some(0xff); 4096];
    for piece in 0..16 {
        for i in (piece * 256..(piece + 1) * 256).filter(|i| !hole.contains(i)) {
            match piece.cmp(&step) {
                std::cmp::Ordering::Less => page[i] = Some(0x11),
                std::cmp::Ordering::Equal => page[i] = None,
                std::cmp::Ordering::Greater => (),
            }
        }
    }
    if step == 17 {
        page[hole].fill(None);
    }
    page
}

#[test]
fn an_interrupted_rebuild_leaves_an_erased_record_for_the_startup_check() {
    let erased = |page: &[Option<u8>], r: usize| {
        page[16 + 36 * r..16 + 36 * (r + 1)]
            .iter()
            .all(|b| *b == Some(0xff))
    };
    for record in 0..14 {
        // Any cut from the finished erase to the start of the final record.
        for step in 0..=16 {
            assert!(erased(&cut_during_rebuild(record, step), record));
        }
        // A cut in the final 36 bytes can escape that check. The selectors are
        // in record 0, so only its own write exposes them this way.
        let page = cut_during_rebuild(record, 17);
        assert!((0..113).all(|r| !erased(&page, r)));
        assert_eq!(page[16..52].contains(&None), record == 0);
    }
    // An interrupted erase itself has no modeled outcome.
}

type Header = [u8; 14 * 32];

// Isolated projection of fields consumed by the base handler on valid inputs.
fn apply(header: &mut Header, command: SharedSolid) {
    let report = command.payload();
    let profile = header[0] as usize;
    let effect = report[1] as usize;
    header[0x14 + profile] = report[1];
    for (offset, value) in [0x40, 0xa0, 0x100].into_iter().zip(&report[2..5]) {
        header[offset + 32 * profile + effect] = *value;
    }
    let start = 0x160 + 3 * effect;
    let rgb = &report[5..8];
    header[start..start + 3].copy_from_slice(if rgb == [255; 3] { &[180; 3] } else { rgb });
}

#[test]
fn interrupted_save_can_split_the_profile_and_shared_color_without_a_blank_group() {
    for profile in 0..3 {
        let mut old = [0x66; 448];
        old[0] = profile as u8;
        old[0x11..0x14].fill(0);
        let mut new = old;
        apply(&mut new, SharedSolid::new([1, 2, 3], 40).unwrap());
        let changes: Vec<_> = (0..14)
            .filter(|&i| old[i * 32..][..32] != new[i * 32..][..32])
            .collect();
        assert_eq!(changes, [0, 2 + profile, 5 + profile, 8 + profile, 11]);
        for completed in 0..=14 {
            let mut stored = old;
            let end = completed * 32;
            stored[..end].copy_from_slice(&new[..end]);
            assert_eq!(stored[0x14 + profile] == 7, completed > 0);
            assert_eq!(stored[0xa7 + 32 * profile] == 8, completed > 5 + profile);
            assert_eq!(stored[0x175..0x178] == [1, 2, 3], completed > 11);
            assert_eq!(&stored[..0x14], &old[..0x14]);
        }
        apply(&mut new, SharedSolid::new([255; 3], 40).unwrap());
        assert_eq!(new[0x175..0x178], [180; 3]);
    }
}

#[test]
fn startup_failures_are_independent_and_a_validity_result_is_not_a_range_check() {
    // The classification is an input. An all-FF comparison cannot substitute
    // for the unknown controller predicate. Assume subsequent reads succeed.
    let startup = |first_flagged: Option<usize>, marker: [u8; 2]| {
        (
            first_flagged.is_some_and(|group| group < 979),
            marker != [0x55, 0xaa],
        )
    };
    let intact = [0x55, 0xaa];
    let damaged = [0x55, 0xff];
    for group in 0..14 {
        assert_eq!(startup(Some(group), intact), (true, false));
        assert_eq!(startup(Some(group), damaged), (true, true));
    }
    assert_eq!(startup(None, damaged), (false, true));
    assert_eq!(startup(None, intact), (false, false));
    // Hypothetical nonblank selector corruption, independent of both tests.
    // Model address selection only. This cannot establish a physical write.
    let slot = |header: &Header| {
        let p = header[0] as usize;
        3 * p + header[0x11 + p] as usize
    };
    let mut header = [0; 448];
    for p in 0..3 {
        header[0] = p;
        for l in 0..3 {
            header[0x11 + p as usize] = l;
            assert!(slot(&header) < 9);
        }
    }
    header[0] = 0;
    header[0x11] = 12;
    assert_eq!(slot(&header), 12);
}
