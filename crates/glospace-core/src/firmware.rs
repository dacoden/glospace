// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
#[cfg(feature = "firmware-check")]
mod artifacts;
#[cfg(feature = "firmware-check")]
mod client;
mod compatibility;
#[cfg(feature = "firmware-check")]
pub mod engine;
#[cfg(feature = "firmware-check")]
mod inspection;
#[cfg(feature = "firmware-check")]
mod messages;
mod model;
#[cfg(feature = "firmware-check")]
mod plan;
#[cfg(feature = "firmware-check")]
pub mod simulation;

#[cfg(feature = "firmware-check")]
pub use artifacts::{
    discover_firmware_artifacts, download_firmware_artifact, verify_firmware_artifact,
    ArtifactKind, ArtifactReceipt, FirmwareArtifact, FirmwareDiscovery,
};
#[cfg(feature = "firmware-check")]
pub use client::check_firmware_updates;
pub use compatibility::compatible_firmware_product_id;
#[cfg(feature = "firmware-check")]
pub use inspection::{
    inspect_firmware_file, inspect_firmware_for_target, inspect_with_release_record, ArtifactScope,
    Attestation, ComponentAdmission, EmbeddedImage, EvidenceStatus, Finding, FirmwareInspection,
    InspectionTarget, MetadataVerdict, MetadataVerification, MissingEvidence, PackageAdmission,
    PeMetadata, RecordKind, RecordedRelease, StaticVersionEvidence,
};
#[cfg(feature = "firmware-check")]
use model::VersionsManifest;
pub use model::{FirmwareCheckStatus, FirmwareComponentStatus, FirmwareUpdateReport};

pub const GLORIOUS_FIRMWARE_MANIFEST_URL: &str =
    "https://gloriouscore.nyc3.digitaloceanspaces.com/CORE2/versions-manifest.prod.json";
pub const FIRMWARE_PRODUCT_ID: &str = "GMMK3PROHE75WiredISO";
pub const FIRMWARE_COMPATIBILITY: &str = "GMMK 3 PRO HE 75% Wired ISO (USB 342D:E3F0)";

#[cfg(all(test, feature = "firmware-check"))]
use client::request_failure_status;
#[cfg(all(test, feature = "firmware-check"))]
use compatibility::evaluate_manifest;

pub fn unchecked_report(
    device: &crate::backend::DeviceDescriptor,
    current: glospace_protocol::FirmwareVersions,
) -> FirmwareUpdateReport {
    let mut report = compatibility::base_report(device, current);
    report.status = FirmwareCheckStatus::NotChecked;
    report.message = "Online availability has not been checked".into();
    report
}

#[cfg(all(test, feature = "firmware-check"))]
mod tests;
