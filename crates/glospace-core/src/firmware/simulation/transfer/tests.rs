// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
use super::*;

fn fixture(component: Component) -> (Vec<u8>, ResponseScript) {
    let script = ResponseScript {
        prepare: if component == Component::Led {
            vec![]
        } else {
            vec![Some(vec![])]
        },
        finalize: vec![Some(if component == Component::Led {
            vec![0, 0x55]
        } else {
            vec![0, 0, 0, 0, 0x55]
        })],
        fail_send: None,
    };
    ((0..65).collect(), script)
}

fn run(component: Component, image: &[u8], script: &ResponseScript) -> TransferReport {
    simulate_transfer_fragment(component, image, &digest(image), script)
}

fn sends(report: &TransferReport, phase: Phase) -> usize {
    report
        .events
        .iter()
        .filter(|e| matches!(e, Event::Send { phase: p, .. } if *p == phase))
        .count()
}

fn known_delay(report: &TransferReport) -> u64 {
    report
        .events
        .iter()
        .filter_map(|e| match e {
            Event::KnownDelayMs(ms) => Some(ms),
            _ => None,
        })
        .sum()
}

#[test]
fn control_vectors_agree_with_independent_python_evidence_tests() {
    // Same nonproprietary 65-byte fixture as test_protocol_evidence.py.
    let image: Vec<u8> = (0..65).collect();
    for component in [Component::Keyboard, Component::Radio] {
        assert_eq!(
            control(component, Phase::Prepare, &image),
            [0xba, 0xc0, 2, 0, 65, 0, 0, 0]
        );
        assert_eq!(
            control(component, Phase::Finalize, &image),
            [0xba, 0xc2, 2, 0, 0x20, 8, 0, 0, 65, 0, 0, 0]
        );
    }
    assert_eq!(
        control(Component::Led, Phase::Prepare, &image),
        [0x41, 2, 0]
    );
    assert_eq!(
        control(Component::Led, Phase::Finalize, &image),
        [0xc1, 0x20, 8, 0, 0]
    );
}

#[test]
fn each_component_completes_only_the_host_marker_test() {
    for component in [Component::Keyboard, Component::Radio, Component::Led] {
        let (image, script) = fixture(component);
        let report = run(component, &image, &script);
        assert_eq!(report.outcome, Outcome::HostMarkerAccepted);
        assert!(
            report.simulation_only && report.responses_are_synthetic && report.image_digest_matches
        );
        assert!(!report.installation_verified && !report.live_flashing_allowed);
        assert!(!report.compatibility_verified && !report.authenticity_verified);
        assert_eq!(sends(&report, Phase::Data), 2);
        assert_eq!(sends(&report, Phase::Prepare), 1);
        assert_eq!(sends(&report, Phase::Finalize), 1);
        assert_eq!(
            known_delay(&report),
            match component {
                Component::Keyboard | Component::Radio => 1130,
                Component::Led => 820,
            }
        );
        assert!(!report.events.contains(&Event::UnknownBlockDelay));
        assert!(report.events.contains(&Event::Send {
            phase: Phase::Data,
            bytes: 1,
            checksum_enum: 2,
            failure: None
        }));
        assert!(!report.events.iter().any(|e| matches!(
            e,
            Event::Read {
                phase: Phase::Data,
                ..
            }
        )));
    }
}

#[test]
fn keyboard_paces_each_attempted_block_and_stops_on_rejection() {
    let (image, mut script) = fixture(Component::Keyboard);
    script.fail_send = Some((2, SendFailure::Rejected)); // Second data block.
    let report = run(Component::Keyboard, &image, &script);
    assert_eq!(report.outcome, Outcome::SendFailed);
    let paced_blocks = report.events.windows(2).filter(|pair| {
        matches!(
            pair,
            [
                Event::KnownDelayMs(5),
                Event::Send {
                    phase: Phase::Data,
                    ..
                }
            ]
        )
    });
    assert_eq!(paced_blocks.count(), 2);
    assert_eq!(sends(&report, Phase::Data), 2);
    assert_eq!(sends(&report, Phase::Finalize), 0);
}

#[test]
fn kb_stale_prepare_reply_can_pass_the_host_final_check() {
    let (image, mut script) = fixture(Component::Keyboard);
    // Prepare overwrites only bytes 0..4, leaving a prior marker at index 4.
    let mut stale = vec![0; 64];
    stale[..5].copy_from_slice(&[0xab, 0xc0, 2, 0, 0x55]);
    script.prepare = vec![Some(stale.clone())];
    script.finalize = vec![Some(stale)];
    let report = run(Component::Keyboard, &image, &script);
    assert_eq!(report.outcome, Outcome::HostMarkerAccepted);
    assert!(!report.installation_verified);
    assert!(!report.live_flashing_allowed);
}

#[test]
fn kb_prepare_accepts_presence_not_contents_and_keeps_success_delay() {
    let (image, mut script) = fixture(Component::Keyboard);
    for response in [vec![], vec![0xff; 64]] {
        script.prepare = vec![None; 9];
        script.prepare.push(Some(response));
        let report = run(Component::Keyboard, &image, &script);
        assert_eq!(report.outcome, Outcome::HostMarkerAccepted);
        assert_eq!(sends(&report, Phase::Prepare), 10);
        assert_eq!(known_delay(&report), 10220);
    }
}

#[test]
fn rejected_prepare_skips_its_read_and_uses_the_next_attempt() {
    for component in [Component::Keyboard, Component::Radio] {
        let (image, mut script) = fixture(component);
        script.fail_send = Some((0, SendFailure::Rejected));
        // The present vector on attempt zero must never make it into a read.
        let exhausted = run(component, &image, &script);
        assert_eq!(exhausted.outcome, Outcome::PrepareExhausted);
        assert_eq!(sends(&exhausted, Phase::Data), 0);
        assert_eq!(known_delay(&exhausted), 10090);
        script.prepare.push(Some(vec![0xaa]));
        let recovered = run(component, &image, &script);
        assert_eq!(recovered.outcome, Outcome::HostMarkerAccepted);
        assert_eq!(sends(&recovered, Phase::Prepare), 2);
        assert_eq!(recovered.events[1], Event::KnownDelayMs(1000));
        assert_eq!(
            recovered.events[4],
            Event::Read {
                phase: Phase::Prepare,
                response: Some(vec![0xaa])
            }
        );
        assert!(!recovered.installation_verified);
    }
}

#[test]
fn wired_iso_radio_runs_all_blocks_even_with_a_retained_prepare_reply() {
    let image = vec![0x31; 129_120];
    // Both scripted completions could expose the same retained receive slot.
    let stale = vec![0xab, 0xc0, 0xe2, 0x07, 0x55];
    let script = ResponseScript {
        prepare: vec![Some(stale.clone())],
        finalize: vec![Some(stale)],
        ..ResponseScript::default()
    };
    let report = run(Component::Radio, &image, &script);
    assert_eq!(report.outcome, Outcome::HostMarkerAccepted);
    assert!(!report.installation_verified);
    assert_eq!(sends(&report, Phase::Data), 2018);
    assert_eq!(
        report
            .events
            .iter()
            .filter(|e| **e == Event::KnownDelayMs(5))
            .count(),
        2018
    );
    assert!(report.events.contains(&Event::Send {
        phase: Phase::Data,
        bytes: 32,
        checksum_enum: 2,
        failure: None,
    }));
}

#[test]
fn ten_missing_prepare_responses_stop_before_data() {
    let (image, mut script) = fixture(Component::Radio);
    script.prepare.clear();
    let report = run(Component::Radio, &image, &script);
    assert_eq!(report.outcome, Outcome::PrepareExhausted);
    assert_eq!(sends(&report, Phase::Prepare), 10);
    assert_eq!(sends(&report, Phase::Data), 0);
    assert_eq!(sends(&report, Phase::Finalize), 0);
    assert_eq!(known_delay(&report), 10100);
}

#[test]
fn led_final_retry_resends_command_and_progress_does_not_prove_success() {
    let (image, mut script) = fixture(Component::Led);
    script.finalize = vec![None, Some(vec![0x55, 0]), None, None, None];
    let report = run(Component::Led, &image, &script);
    assert_eq!(report.outcome, Outcome::FinalRejected);
    assert_eq!(sends(&report, Phase::Finalize), 5);
    assert_eq!(known_delay(&report), 3220);
    assert_eq!(report.events.last(), Some(&Event::LedProgressEndpoint));
    script.finalize[2] = Some(vec![0, 0x55]);
    let report = run(Component::Led, &image, &script);
    assert_eq!(report.outcome, Outcome::HostMarkerAccepted);
    assert_eq!(sends(&report, Phase::Finalize), 3);
}

#[test]
fn kb_final_has_one_attempt_and_no_automatic_recovery() {
    let (image, mut script) = fixture(Component::Keyboard);
    script.finalize.clear();
    let report = run(Component::Keyboard, &image, &script);
    assert_eq!(report.outcome, Outcome::FinalRejected);
    assert_eq!(sends(&report, Phase::Finalize), 1);
    assert!(matches!(
        report.events.last(),
        Some(Event::Read {
            phase: Phase::Finalize,
            response: None
        })
    ));
}

#[test]
fn present_short_final_responses_report_vendor_bounds_path_without_panicking() {
    for component in [Component::Keyboard, Component::Radio, Component::Led] {
        let (image, mut script) = fixture(component);
        for len in 0..if component == Component::Led { 2 } else { 5 } {
            script.finalize = vec![Some(vec![0x55; len])];
            let report = run(component, &image, &script);
            assert_eq!(report.outcome, Outcome::VendorBoundsFailure);
            assert!(!report.events.contains(&Event::LedProgressEndpoint));
        }
    }
}

#[test]
fn block_rejection_or_disconnect_stops_without_retries_or_finalize() {
    for component in [Component::Keyboard, Component::Radio, Component::Led] {
        let (image, mut script) = fixture(component);
        for index in 1..=2 {
            for failure in [SendFailure::Rejected, SendFailure::Disconnected] {
                script.fail_send = Some((index, failure));
                let report = run(component, &image, &script);
                assert_eq!(report.outcome, failure_outcome(failure));
                assert_eq!(sends(&report, Phase::Data), index);
                assert_eq!(sends(&report, Phase::Finalize), 0);
            }
        }
    }
}

#[test]
fn led_ignores_prepare_failure_in_host_fragment_not_in_safety_policy() {
    let (image, mut script) = fixture(Component::Led);
    script.fail_send = Some((0, SendFailure::Rejected));
    let report = run(Component::Led, &image, &script);
    assert_eq!(report.outcome, Outcome::HostMarkerAccepted);
    assert_eq!(sends(&report, Phase::Data), 2);
    assert!(!report.installation_verified);
}

#[test]
fn explicit_control_send_disconnect_ends_the_fixture_session() {
    for component in [Component::Keyboard, Component::Radio, Component::Led] {
        let (image, mut script) = fixture(component);
        for index in if component == Component::Led {
            vec![3]
        } else {
            vec![0, 3]
        } {
            script.fail_send = Some((index, SendFailure::Disconnected));
            let report = run(component, &image, &script);
            assert_eq!(report.outcome, Outcome::Disconnected);
            assert!(matches!(
                report.events.last(),
                Some(Event::Send {
                    failure: Some(SendFailure::Disconnected),
                    ..
                })
            ));
        }
    }
}

#[test]
fn invalid_or_corrupt_image_rejected_before_any_modeled_send() {
    let (image, script) = fixture(Component::Keyboard);
    let oversized = vec![0; MAX_IMAGE + 1];
    for bad in [vec![], oversized, vec![1; 65]] {
        let report =
            simulate_transfer_fragment(Component::Keyboard, &bad, &digest(&image), &script);
        assert_eq!(report.outcome, Outcome::RejectedInput);
        assert!(report.events.is_empty());
    }
    let mut reordered = image.clone();
    reordered.swap(0, 1); // Additive sum collision must not pass digest validation.
    assert!(
        simulate_transfer_fragment(Component::Keyboard, &reordered, &digest(&image), &script)
            .events
            .is_empty()
    );
}

#[test]
fn oversized_or_inapplicable_response_scripts_rejected_before_transfer() {
    let (image, _) = fixture(Component::Keyboard);
    for (component, script) in [
        (
            Component::Keyboard,
            ResponseScript {
                prepare: vec![None; 11],
                ..Default::default()
            },
        ),
        (
            Component::Keyboard,
            ResponseScript {
                finalize: vec![None; 2],
                ..Default::default()
            },
        ),
        (
            Component::Led,
            ResponseScript {
                prepare: vec![None],
                ..Default::default()
            },
        ),
        (
            Component::Led,
            ResponseScript {
                finalize: vec![None; 6],
                ..Default::default()
            },
        ),
        (
            Component::Keyboard,
            ResponseScript {
                finalize: vec![Some(vec![0; 65])],
                ..Default::default()
            },
        ),
        (
            Component::Keyboard,
            ResponseScript {
                fail_send: Some((usize::MAX, SendFailure::Rejected)),
                ..Default::default()
            },
        ),
    ] {
        let report = run(component, &image, &script);
        assert_eq!(report.outcome, Outcome::RejectedInput);
        assert!(report.events.is_empty());
    }
}

#[test]
fn partial_component_result_never_completes_another_component() {
    let (image, script) = fixture(Component::Keyboard);
    assert_eq!(
        run(Component::Keyboard, &image, &script).outcome,
        Outcome::HostMarkerAccepted
    );
    let report = run(Component::Radio, &image, &ResponseScript::default());
    assert_eq!(report.outcome, Outcome::PrepareExhausted);
    assert!(!report.installation_verified && !report.live_flashing_allowed);
}

#[test]
fn failed_final_can_only_be_retried_in_a_fresh_memory_session() {
    let (image, mut script) = fixture(Component::Keyboard);
    script.finalize.clear();
    assert_eq!(
        run(Component::Keyboard, &image, &script).outcome,
        Outcome::FinalRejected
    );
    let (_, script) = fixture(Component::Keyboard);
    let report = run(Component::Keyboard, &image, &script);
    assert_eq!(sends(&report, Phase::Prepare), 1);
    assert_eq!(sends(&report, Phase::Data), 2);
    assert!(!report.installation_verified); // No simulated persistent flash/resume claim.
}
