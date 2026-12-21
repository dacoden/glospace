// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
//! Executable safety-policy model using synthetic images and a memory-only mock.
//!
//! The fixed scenarios here exercise safety policy, not the vendor wire protocol.
//! [`transfer`] separately models recovered host transfer fragments against a
//! memory-only scripted transport. Neither model has a device handle or live adapter.
pub use super::plan::Component;
use super::plan::{digest, preflight, Identity, Image};
use serde::Serialize;

pub mod transfer;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "stage", rename_all = "kebab-case")]
enum MockOperation {
    Begin {
        component: Component,
    },
    Transfer {
        component: Component,
        offset: usize,
        bytes: usize,
    },
    Finish {
        component: Component,
    },
    ReadVersion {
        component: Component,
    },
}

/// Only a fixture: has no file, network, process or hardware operations.
struct MockDevice {
    identity: Identity,
    reported_versions: [u16; 3],
    fail_at_operation: Option<usize>,
    operations: Vec<MockOperation>,
}

impl MockDevice {
    fn record(&mut self, operation: MockOperation) -> Result<(), &'static str> {
        self.operations.push(operation);
        if self.fail_at_operation == Some(self.operations.len() - 1) {
            Err("Mock transport interrupted; device state is uncertain")
        } else {
            Ok(())
        }
    }
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum SimulationOutcome {
    RejectedBeforeTransfer,
    RecoveryRequired,
    SimulatedSuccess,
}

#[derive(Debug, Serialize)]
pub struct SimulationReport {
    pub scenario: &'static str,
    pub simulation_only: bool,
    pub live_flashing_allowed: bool,
    pub outcome: SimulationOutcome,
    pub message: String,
    /// Components whose mock post-update version matched, not just write counts.
    verified_components: Vec<Component>,
    operations: Vec<MockOperation>,
}

fn run(scenario: &'static str, mut device: MockDevice, images: &[Image]) -> SimulationReport {
    let mut report = SimulationReport {
        scenario,
        simulation_only: true,
        live_flashing_allowed: false,
        outcome: SimulationOutcome::RejectedBeforeTransfer,
        message: String::new(),
        verified_components: Vec::new(),
        operations: Vec::new(),
    };
    if let Err(error) = preflight(&device.identity, images) {
        report.message = error.into();
        return report;
    }
    let result = (|| -> Result<(), &'static str> {
        for (index, image) in images.iter().enumerate() {
            let component = image.component;
            device.record(MockOperation::Begin { component })?;
            // Arbitrary fixture chunk size: deliberately NOT a HID packet size.
            for (chunk, data) in image.bytes.chunks(7).enumerate() {
                device.record(MockOperation::Transfer {
                    component,
                    offset: chunk * 7,
                    bytes: data.len(),
                })?;
            }
            device.record(MockOperation::Finish { component })?;
            device.record(MockOperation::ReadVersion { component })?;
            if device.reported_versions[index] != image.expected_version {
                return Err("Post-update version mismatch despite acknowledged transfers");
            }
            report.verified_components.push(component);
        }
        Ok(())
    })();
    report.operations = device.operations;
    match result {
        Ok(()) => {
            report.outcome = SimulationOutcome::SimulatedSuccess;
            report.message = "All mock versions matched; this legacy scenario performs no independent installed-image verification".into();
        }
        Err(error) => {
            report.outcome = SimulationOutcome::RecoveryRequired;
            report.message = format!("{error}. Stop; retain the completed-component journal. No automatic retry, rollback, reset or recovery write.");
        }
    }
    report
}

fn fixture() -> (MockDevice, Vec<Image>) {
    let identity = Identity {
        product: "SYNTHETIC-TEST-BOARD",
        board_revision: Some("fixture-revision"),
        bootloader: Some("fixture-loader"),
    };
    let images = [Component::Keyboard, Component::Radio, Component::Led]
        .into_iter()
        .enumerate()
        .map(|(index, component)| {
            let bytes = vec![index as u8 + 1; 20];
            Image {
                component,
                expected_sha256: digest(&bytes),
                bytes,
                expected_version: 2,
                identity: identity.clone(),
            }
        })
        .collect();
    (
        MockDevice {
            identity,
            reported_versions: [2; 3],
            fail_at_operation: None,
            operations: Vec::new(),
        },
        images,
    )
}

/// Runs fixed, deterministic, memory-only scenarios. No supplied firmware is used.
pub fn simulate_firmware_scenarios() -> Vec<SimulationReport> {
    let mut reports = Vec::new();
    for scenario in [
        "success",
        "interruption",
        "invalid-image",
        "mismatched-device",
        "unknown-revision",
        "partial-failure",
        "version-mismatch",
        "recovery-identity-mismatch",
    ] {
        let (mut device, mut images) = fixture();
        match scenario {
            "interruption" => device.fail_at_operation = Some(2),
            // Corrupt the LAST image: preflight must reject before updating the first.
            "invalid-image" => images[2].bytes[0] ^= 1,
            "mismatched-device" => device.identity.product = "OTHER-TEST-BOARD",
            "unknown-revision" => device.identity.board_revision = None,
            "partial-failure" => device.fail_at_operation = Some(8),
            "version-mismatch" => device.reported_versions[0] = 1,
            "recovery-identity-mismatch" => device.identity.bootloader = Some("different-loader"),
            _ => {}
        }
        reports.push(run(scenario, device, &images));
    }
    reports
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn success_requires_all_post_update_versions() {
        let (device, images) = fixture();
        let report = run("success", device, &images);
        assert_eq!(report.outcome, SimulationOutcome::SimulatedSuccess);
        assert_eq!(report.verified_components.len(), 3);
        assert_eq!(report.operations.len(), 18);
        assert!(!report.live_flashing_allowed);
    }

    #[test]
    fn interrupted_session_stops_immediately_without_retry_or_rollback() {
        // Covers interruption during begin, every chunk, finish AND version query.
        for at in 0..18 {
            let (mut device, images) = fixture();
            device.fail_at_operation = Some(at);
            let report = run("interruption", device, &images);
            assert_eq!(report.outcome, SimulationOutcome::RecoveryRequired);
            assert_eq!(report.operations.len(), at + 1);
            assert_eq!(report.verified_components.len(), at / 6);
            assert!(!report.live_flashing_allowed);
        }
    }

    #[test]
    fn all_scenarios_enforce_preflight_and_postflight() {
        for report in simulate_firmware_scenarios() {
            assert!(report.simulation_only);
            assert!(!report.live_flashing_allowed);
            match report.scenario {
                "success" => assert_eq!(report.outcome, SimulationOutcome::SimulatedSuccess),
                "version-mismatch" => {
                    assert_eq!(report.outcome, SimulationOutcome::RecoveryRequired);
                    assert!(report.verified_components.is_empty());
                    assert_eq!(report.operations.len(), 6);
                }
                "partial-failure" => {
                    assert_eq!(report.verified_components, [Component::Keyboard]);
                    assert_eq!(report.outcome, SimulationOutcome::RecoveryRequired);
                    assert_eq!(report.operations.len(), 9);
                }
                "interruption" => assert_eq!(report.outcome, SimulationOutcome::RecoveryRequired),
                _ => {
                    assert_eq!(report.outcome, SimulationOutcome::RejectedBeforeTransfer);
                    assert!(report.operations.is_empty());
                }
            }
        }
    }

    #[test]
    fn duplicate_missing_empty_and_wrong_revision_images_are_rejected_before_transfer() {
        for mutation in 0..4 {
            let (device, mut images) = fixture();
            match mutation {
                0 => {
                    images.pop();
                }
                1 => images[1].component = Component::Keyboard,
                2 => images[1].bytes.clear(),
                _ => images[1].identity.board_revision = Some("other-revision"),
            }
            let report = run("invalid-plan", device, &images);
            assert_eq!(report.outcome, SimulationOutcome::RejectedBeforeTransfer);
            assert!(report.operations.is_empty());
        }
    }

    #[test]
    fn recovery_requires_fresh_identity_and_complete_image_validation() {
        let (mut interrupted, images) = fixture();
        interrupted.fail_at_operation = Some(8);
        assert_eq!(
            run("interrupted", interrupted, &images).outcome,
            SimulationOutcome::RecoveryRequired
        );
        // No resume API. A new mock session must pass all checks again.
        let (mut replacement, _) = fixture();
        replacement.identity.bootloader = None;
        assert!(run("unknown-recovery", replacement, &images)
            .operations
            .is_empty());
        let (fresh, _) = fixture();
        assert_eq!(
            run("synthetic-recovery", fresh, &images).outcome,
            SimulationOutcome::SimulatedSuccess
        );
    }
}
