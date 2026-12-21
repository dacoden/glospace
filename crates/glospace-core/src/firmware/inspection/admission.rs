// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
//! An assessment of evidence for stock firmware. This module produces no executable plan.
use super::reference::{
    Application, ArtifactScope, APPLICATIONS, SUPPORT_UPDATER_SHA256, SUPPORT_ZIP_SHA256,
};
use crate::firmware::{plan::Component, FIRMWARE_COMPATIBILITY, FIRMWARE_PRODUCT_ID};
use serde::Serialize;

#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum EvidenceStatus {
    Confirmed,
    Inferred,
    Unknown,
    Conflicting,
}

#[derive(Debug, Serialize)]
pub struct Finding {
    pub status: EvidenceStatus,
    pub basis: &'static str,
}

impl Finding {
    fn new(status: EvidenceStatus, basis: &'static str) -> Self {
        Self { status, basis }
    }
}

/// Optional caller statements for offline comparison. Neither field is a device measurement.
#[derive(Debug, Default, Serialize)]
pub struct InspectionTarget {
    pub product_id: Option<String>,
    pub pcb_revision: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct ComponentAdmission {
    pub component: Component,
    pub application_sha256: &'static str,
    pub application_bytes: usize,
    /// Coordinates in the fingerprinted ROYUAN updater, even when inspecting the outer ZIP.
    pub updater_file_range: std::ops::Range<usize>,
    pub offset_in_container: usize,
    /// Linked address range on this component, independent of physical erase geometry.
    pub linked_application_range: std::ops::Range<usize>,
    pub identity_and_integrity: Finding,
    pub controller_interface: Finding,
    pub version_hex: &'static str,
    pub version_evidence: Finding,
    pub release_label_consistency: Finding,
    pub recovery_route: Finding,
}

#[derive(Debug, Serialize)]
pub struct MissingEvidence {
    pub code: &'static str,
    pub needed: &'static str,
}

#[derive(Debug, Serialize)]
pub struct RecordedRelease {
    pub label: &'static str,
    pub product_id: &'static str,
    pub model: &'static str,
    pub support_zip_sha256: &'static str,
    pub updater_sha256: &'static str,
}

/// These findings apply to every included component. Missing prerequisites are never
/// filled from a CLI target, simulated handle, version string or local image digest.
#[derive(Debug, Serialize)]
pub struct PackageAdmission {
    pub scope: ArtifactScope,
    pub structure: Finding,
    pub provenance: Finding,
    pub authenticity: Finding,
    pub recorded_release: Option<RecordedRelease>,
    pub requested_target: InspectionTarget,
    pub target_model: Finding,
    pub pcb_revision: Finding,
    pub installed_loader_compatibility: Finding,
    pub persistent_storage_preservation: Finding,
    pub calibration_and_provisioning: Finding,
    pub recovery_readiness: Finding,
    pub components: Vec<ComponentAdmission>,
    pub blockers: Vec<MissingEvidence>,
    pub release_metadata: Option<super::MetadataVerification>,
    pub execution_authorized: bool,
}

impl PackageAdmission {
    pub(super) fn record_verification(&mut self, verification: super::MetadataVerification) {
        // A scoped review can settle the release-to-image binding without authenticating
        // the upstream publisher or settling the independent exact-board and recovery gates.
        if verification.image_bindings_matched
            && !verification.fixture_only_authority
            && matches!(
                self.scope,
                ArtifactScope::SupportZip | ArtifactScope::SupportUpdater
            )
            && matches!(
                verification.outcome,
                super::MetadataVerdict::BoardProfileUnavailable
                    | super::MetadataVerdict::TargetUnknown
                    | super::MetadataVerdict::MatchedOfflineRecord
            )
        {
            self.blockers
                .retain(|b| b.code != "trusted-release-evidence");
        }
        self.release_metadata = Some(verification);
    }
}

fn component(app: &Application, scope: ArtifactScope) -> ComponentAdmission {
    use EvidenceStatus::*;
    let (interface, route) = match app.pin.component {
        Component::Keyboard => ("WCH CH32V30x D8C-compatible USBHS and interrupt map. Exact part and stepping unknown.",
            "Resident KB USB loader requires an intact prefix, matching marker and functioning USB."),
        Component::Radio => ("Yichip YC3121 ROM API fingerprint in RF prefix. Exact part and mask ROM unknown.",
            "The stock USB repair route to RF requires a working KB application bridge."),
        Component::Led => ("Yichip YC3121 ROM API fingerprint in LED prefix. Exact part and mask ROM unknown.",
            "The stock USB repair route to LED requires working KB and RF application bridges."),
    };
    let integrity = match scope {
        ArtifactScope::SupportZip => "Exact ZIP digest anchors the archived member, role and application hashes. Members were not read in this inspection.",
        ArtifactScope::SupportUpdater => "Rehashed application and container ranges in the inspected PE match the reviewed role-specific pins.",
        ArtifactScope::RecordedApplication => "Whole input matches the recorded application SHA-256 for this role.",
        ArtifactScope::RecordedContainer => "Whole input matches the recorded container SHA-256. The application hash comes from that container's inventory.",
        _ => unreachable!("Only image-bearing references produce component evidence"),
    };
    let start = app.updater_application_offset();
    let linked_start = match app.pin.component {
        Component::Keyboard => 0x08005000,
        Component::Radio | Component::Led => 0x01010200,
    };
    ComponentAdmission {
        component: app.pin.component,
        application_sha256: app.pin.sha256,
        application_bytes: app.pin.bytes,
        updater_file_range: start..start + app.pin.bytes,
        offset_in_container: app.prefix_bytes,
        linked_application_range: linked_start..linked_start + app.pin.bytes,
        identity_and_integrity: Finding::new(Confirmed, integrity),
        controller_interface: Finding::new(Inferred, interface),
        version_hex: app.version,
        version_evidence: Finding::new(Confirmed, app.version_source),
        release_label_consistency: if app.pin.component == Component::Keyboard {
            Finding::new(
            Conflicting,
            "Archived package label says KBv104. This KB handler encodes 0103 and the owner reported KBv103 after recovery. The cause of the label discrepancy is unknown.",
        )
        } else {
            Finding::new(
                Confirmed,
                "The archived package label agrees with this image's ordinary version handler.",
            )
        },
        recovery_route: Finding::new(Inferred, route),
    }
}

pub(super) fn assess(
    scope: ArtifactScope,
    hash: &str,
    pe_parsed: bool,
    target: InspectionTarget,
) -> PackageAdmission {
    use ArtifactScope::*;
    use EvidenceStatus::*;
    let components: Vec<_> = APPLICATIONS
        .iter()
        .filter(|app| app.represented_by(hash))
        .map(|app| component(app, scope))
        .collect();
    let target_model = if components.is_empty() {
        Finding::new(
            Unknown,
            "No recognized component release binds this input to a product.",
        )
    } else if target
        .product_id
        .as_deref()
        .is_some_and(|id| id != FIRMWARE_PRODUCT_ID)
    {
        Finding::new(
            Conflicting,
            "Caller-supplied product differs from the support package's recorded wired ISO target.",
        )
    } else {
        Finding::new(
            Confirmed,
            "Recorded support-package target and CORE model mapping only. No installed device was queried.",
        )
    };
    let mut blockers = Vec::new();
    if !matches!(scope, SupportZip | SupportUpdater) {
        blockers.push(MissingEvidence {
            code: "no-complete-release",
            needed: "Supply a reviewed complete release. A single image, support resource or unrecognized file cannot bind the component set.",
        });
    }
    if target_model.status == Conflicting {
        blockers.push(MissingEvidence {
            code: "target-mismatch",
            needed: "Obtain a package issued for the intended product.",
        });
    }
    if components
        .iter()
        .any(|c| c.release_label_consistency.status == Conflicting)
    {
        blockers.push(MissingEvidence {
            code: "kb-release-label",
            needed: "Ask Glorious which KB image and reported version belong to this package and revision.",
        });
    }
    for (code, needed) in [
        (
            "trusted-release-evidence",
            "Obtain scoped release evidence binding these component identities, image ranges and digests. An independently trusted GloSpace reviewer can provide it.",
        ),
        (
            "revision-and-loader",
            "Obtain the supported PCB, part/ROM, loader and boot-signature matrix and independently identify the target revision.",
        ),
        (
            "persistent-records",
            "Obtain marker/erase ownership, per-unit calibration and provisioning coverage and a supported backup/restore procedure.",
        ),
        (
            "independent-recovery",
            "Establish supported entry and factory restoration for each component with a failed application or bridge.",
        ),
        (
            "session-and-freshness",
            "Establish device continuity, per-block service and a fresh producer result across loader/application transitions.",
        ),
        (
            "post-boot-verification",
            "Establish independent post-recovery readback or equivalent durable verification on the exact board; include same-version installation.",
        ),
        (
            "physical-transport-unavailable",
            "GloSpace exposes only a project-owned memory transport to its firmware engine.",
        ),
    ] {
        blockers.push(MissingEvidence { code, needed });
    }
    let structure = match scope {
        SupportZip => Finding::new(
            Confirmed,
            "Exact fingerprint of the privately inventoried ZIP. Member CRCs and the embedded updater were verified in the archived analysis.",
        ),
        SupportUpdater => Finding::new(
            Confirmed,
            "Bounded PE headers, section ranges and recorded component slices passed inspection.",
        ),
        RecordedApplication | RecordedContainer => Finding::new(
            Confirmed,
            "Exact recorded image or container bytes. No complete release structure in this input.",
        ),
        _ if pe_parsed => Finding::new(
            Unknown,
            "PE header and section bounds passed. Firmware package structure remains unknown.",
        ),
        _ => Finding::new(Unknown, "No supported package structure established for this input."),
    };
    let provenance = if scope == Unrecognized {
        Finding::new(Unknown, "No match in the local support-package inventory.")
    } else {
        Finding::new(
            Confirmed,
            "Bytes match the local inventory of the package the owner received from Glorious Support. Attribution is historical.",
        )
    };
    PackageAdmission {
        scope,
        structure,
        provenance,
        authenticity: Finding::new(
            Unknown,
            "Glorious publisher authentication of these artifact bytes is unestablished.",
        ),
        recorded_release: (scope != Unrecognized).then_some(RecordedRelease {
            label: "v104-200-101",
            product_id: FIRMWARE_PRODUCT_ID,
            model: FIRMWARE_COMPATIBILITY,
            support_zip_sha256: SUPPORT_ZIP_SHA256,
            updater_sha256: SUPPORT_UPDATER_SHA256,
        }),
        requested_target: target,
        target_model,
        pcb_revision: Finding::new(
            Unknown,
            "No authenticated list of compatible PCB revisions. A caller-supplied revision cannot resolve this.",
        ),
        installed_loader_compatibility: Finding::new(
            Unknown,
            "No binding to the target unit's installed loader revision, protections or boot policy.",
        ),
        persistent_storage_preservation: Finding::new(
            Unknown,
            "Application file ranges do not establish erase geometry or preservation of markers and resident loaders.",
        ),
        calibration_and_provisioning: Finding::new(Unknown,"Per-unit records, backup coverage and restoration rights are unresolved."),
        recovery_readiness: Finding::new(
            Unknown,
            "Independent exact-board recovery and durable installed-image verification remain unestablished. Synthetic producer stamps and destination reads are fixture-only.",
        ),
        components,
        blockers,
        release_metadata: None,
        execution_authorized: false,
    }
}

#[cfg(test)]
mod tests {
    use super::super::reference::identify;
    use super::*;

    // These are catalog tests. Caller input cannot supply the digest used by the inspector.
    fn report(hash: &str, product: Option<&str>, revision: Option<&str>) -> PackageAdmission {
        let scope = identify(hash).0;
        assess(
            scope,
            hash,
            scope == ArtifactScope::SupportUpdater,
            InspectionTarget {
                product_id: product.map(str::to_string),
                pcb_revision: revision.map(str::to_string),
            },
        )
    }

    #[test]
    fn recognized_release_has_three_roles_and_separate_machine_readable_blockers() {
        for hash in [SUPPORT_ZIP_SHA256, SUPPORT_UPDATER_SHA256] {
            let admission = report(hash, Some(FIRMWARE_PRODUCT_ID), None);
            assert_eq!(admission.components.len(), 3);
            assert_eq!(admission.structure.status, EvidenceStatus::Confirmed);
            assert_eq!(admission.provenance.status, EvidenceStatus::Confirmed);
            assert_eq!(admission.target_model.status, EvidenceStatus::Confirmed);
            assert_eq!(admission.authenticity.status, EvidenceStatus::Unknown);
            assert_eq!(admission.recovery_readiness.status, EvidenceStatus::Unknown);
            assert!(!admission.execution_authorized);
            let codes: Vec<_> = admission.blockers.iter().map(|b| b.code).collect();
            for mandatory in [
                "trusted-release-evidence",
                "revision-and-loader",
                "independent-recovery",
                "session-and-freshness",
                "post-boot-verification",
                "persistent-records",
                "physical-transport-unavailable",
            ] {
                assert!(codes.contains(&mandatory));
            }
            assert!(codes.contains(&"kb-release-label"));
            for (record, (role, version, status)) in admission.components.iter().zip([
                (Component::Keyboard, "0103", EvidenceStatus::Conflicting),
                (Component::Radio, "0200", EvidenceStatus::Confirmed),
                (Component::Led, "0101", EvidenceStatus::Confirmed),
            ]) {
                assert_eq!(record.component, role);
                assert_eq!(record.version_hex, version);
                assert_eq!(record.release_label_consistency.status, status);
                assert_eq!(record.updater_file_range.len(), record.application_bytes);
                assert_eq!(
                    record.linked_application_range.len(),
                    record.application_bytes
                );
            }
            for (i, app) in APPLICATIONS.iter().enumerate() {
                let end = app.updater_application_offset() + app.pin.bytes;
                for other in &APPLICATIONS[i + 1..] {
                    assert!(
                        end <= other.container_start
                            || other.updater_application_offset() + other.pin.bytes
                                <= app.container_start
                    );
                }
            }
        }
    }

    #[test]
    fn target_claims_cannot_supply_revision_or_override_model_conflict() {
        for rev in [None, Some("A or B"), Some("A")] {
            let admission = report(SUPPORT_ZIP_SHA256, Some("GMMK3PROHE75WiredANSI"), rev);
            assert_eq!(admission.target_model.status, EvidenceStatus::Conflicting);
            assert!(admission
                .blockers
                .iter()
                .any(|b| b.code == "target-mismatch"));
            assert_eq!(admission.pcb_revision.status, EvidenceStatus::Unknown);
            assert!(!admission.execution_authorized);
            let matching = report(SUPPORT_ZIP_SHA256, Some(FIRMWARE_PRODUCT_ID), rev);
            assert_eq!(matching.pcb_revision.status, EvidenceStatus::Unknown);
            assert_eq!(
                matching.installed_loader_compatibility.status,
                EvidenceStatus::Unknown
            );
        }
    }

    #[test]
    fn partial_inputs_cannot_borrow_the_other_components_bindings() {
        for app in &APPLICATIONS {
            for hash in [app.pin.sha256, app.container_sha256] {
                let admission = report(hash, None, None);
                assert_eq!(admission.components.len(), 1);
                assert_eq!(admission.components[0].component, app.pin.component);
                assert!(admission
                    .blockers
                    .iter()
                    .any(|b| b.code == "no-complete-release"));
                assert!(!admission.execution_authorized);
            }
        }
        let unknown = report("not a reviewed digest", Some(FIRMWARE_PRODUCT_ID), None);
        assert!(unknown.components.is_empty());
        assert!(unknown.recorded_release.is_none());
        assert_eq!(unknown.target_model.status, EvidenceStatus::Unknown);
    }
}
