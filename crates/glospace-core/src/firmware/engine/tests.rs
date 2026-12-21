// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
use super::*;

fn exercise(component: Component, fault: Fault) -> EngineReport {
    run(
        "test",
        MemoryDevice::new(component, fault),
        &synthetic::package(),
    )
}

#[test]
fn completes_every_component_in_order_with_separate_evidence() {
    let report = exercise(Component::Keyboard, Fault::None);
    assert_eq!(report.stopped, None);
    assert_eq!(
        report.recovery,
        RecoveryAssessment::AllFixtureImagesVerified
    );
    assert!(
        report.logical_update_complete && report.simulation_only && !report.live_flashing_allowed
    );
    assert_eq!(report.components.len(), 3);
    for (journal, (component, blocks)) in report.components.iter().zip([
        (Component::Keyboard, 218),
        (Component::Radio, 2018),
        (Component::Led, 536),
    ]) {
        assert_eq!(journal.component, component);
        assert_eq!(journal.blocks_completed, blocks);
        assert_eq!(
            journal.stages,
            [
                Stage::Planned,
                Stage::Ready,
                Stage::TransportComplete,
                Stage::LoaderReportedPass,
                Stage::ApplicationRecovered,
                Stage::VersionConfirmed,
                Stage::SyntheticReadbackVerified
            ]
        );
    }
}

#[test]
fn inadmissible_packages_never_start_the_first_component() {
    for case in 0..8 {
        let mut package = synthetic::package();
        match case {
            0 => package.swap(1, 2),
            1 => package[2].identity.board_revision = None,
            2 => package[2].identity.bootloader = Some("different loader"),
            3 => package[2].bytes[0] ^= 1,
            4 => package[2].bytes.clear(),
            5 => package[2].expected_version = 0xff,
            6 => {
                package[2].bytes[0] ^= 1;
                package[2].expected_sha256 = digest(&package[2].bytes);
            }
            _ => {
                package.pop();
            }
        }
        let report = run(
            "bad plan",
            MemoryDevice::new(Component::Keyboard, Fault::None),
            &package,
        );
        assert!(matches!(report.stopped, Some(Stop::InvalidPlan(_))));
        assert!(report.components.is_empty());
        assert_eq!(report.recovery, RecoveryAssessment::NoTransferStarted);
    }
    let report = exercise(Component::Keyboard, Fault::UnknownRecoveryRoute);
    assert_eq!(report.stopped, Some(Stop::RecoveryRouteUnknown));
    assert!(report.components.is_empty());
}

#[test]
fn uncertainty_stops_each_component_at_last_observed_stage() {
    for (fault, reason, last) in [
        (
            Fault::RejectPrepare,
            Stop::PreparationRejected,
            Stage::Planned,
        ),
        (Fault::InterruptData, Stop::Interrupted, Stage::Ready),
        (
            Fault::LostFinal,
            Stop::FinalReplyMissing,
            Stage::TransportComplete,
        ),
        (
            Fault::StaleFinal,
            Stop::StaleEvidence,
            Stage::TransportComplete,
        ),
        (
            Fault::UnattributedResult,
            Stop::UnknownFreshness,
            Stage::TransportComplete,
        ),
        (
            Fault::LoaderMismatch,
            Stop::LoaderRejected,
            Stage::TransportComplete,
        ),
        (
            Fault::MissingApplication,
            Stop::ApplicationRecoveryUnknown,
            Stage::LoaderReportedPass,
        ),
        (
            Fault::AmbiguousReturn,
            Stop::AmbiguousDevice,
            Stage::LoaderReportedPass,
        ),
        (
            Fault::DifferentUnit,
            Stop::DiscontinuousUnit,
            Stage::LoaderReportedPass,
        ),
        (
            Fault::WrongVersion,
            Stop::VersionMismatch,
            Stage::ApplicationRecovered,
        ),
        (
            Fault::CorruptAfterRestart,
            Stop::ReadbackMismatch,
            Stage::VersionConfirmed,
        ),
        (
            Fault::NoReadback,
            Stop::ReadbackUnavailable,
            Stage::VersionConfirmed,
        ),
    ] {
        for c in [Component::Keyboard, Component::Radio, Component::Led] {
            let report = exercise(c, fault);
            assert_eq!(report.stopped, Some(reason));
            assert!(!report.logical_update_complete);
            let journal = report.components.last().unwrap();
            assert_eq!(journal.component, c);
            assert_eq!(journal.stages.last(), Some(&last));
            let assessment = match reason {
                Stop::ReadbackMismatch => RecoveryAssessment::RunningImageDiffers,
                Stop::VersionMismatch | Stop::ReadbackUnavailable => {
                    RecoveryAssessment::RunningImageUnverified
                }
                _ => RecoveryAssessment::ApplicationStateUnknown,
            };
            assert_eq!(report.recovery, assessment);
            if fault == Fault::InterruptData {
                assert_eq!(journal.blocks_completed, 1);
            }
        }
    }
    let report = exercise(Component::Radio, Fault::ChangedHandle);
    assert_eq!(report.stopped, Some(Stop::HandleChanged));
}

#[test]
fn matching_bytes_or_new_get_on_same_path_cannot_establish_freshness() {
    let device = MemoryDevice::new(Component::Keyboard, Fault::None);
    let handle = device.selected();
    let old = Dispatch::new(handle);
    let current = Dispatch::new(handle);
    assert_eq!(
        current.consume(Evidence::from_dispatch(&old, 0x55)),
        Err(Stop::StaleEvidence)
    );
    let reopened = Dispatch::new(Handle {
        generation: 2,
        ..handle
    });
    assert_eq!(
        reopened.consume(Evidence::from_dispatch(&current, 0x55)),
        Err(Stop::HandleChanged)
    );
    assert_eq!(
        select(&[], handle, Mode::KeyboardLoader),
        Err(Stop::MissingDevice)
    );
    assert_eq!(
        select(
            &[Handle {
                mode: Mode::KeyboardLoader,
                ..handle
            }],
            handle,
            Mode::KeyboardLoader
        ),
        Err(Stop::HandleChanged)
    );
}

#[test]
fn truncated_or_contradictory_final_fields_cannot_pass_on_marker_alone() {
    for c in [Component::Keyboard, Component::Radio] {
        let message = control(c, Phase::Finalize, &[1, 2]);
        let mut reply = vec![0xab, 0xc2, 1, 0, 0x55, 3, 0, 0, 0, 0, 0, 0, 0];
        let n = if c == Component::Keyboard { 8 } else { 13 };
        for short in 0..n {
            assert_eq!(
                check_final(c, &message, &reply[..short]),
                Err(Stop::LoaderRejected)
            );
        }
        for i in 0..n {
            reply[i] ^= 1;
            assert_eq!(check_final(c, &message, &reply), Err(Stop::LoaderRejected));
            reply[i] ^= 1;
        }
    }
    assert_eq!(
        check_final(Component::Led, &[], &[0xc0, 0x55]),
        Err(Stop::LoaderRejected)
    );
}
