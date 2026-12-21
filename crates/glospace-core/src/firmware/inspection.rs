// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
//! Offline metadata only. Known offsets are used only after a whole-file hash match.
//! No image extraction, process execution, network access or device access.
mod admission;
mod metadata;
mod pe;
mod reference;

use super::artifacts::{copy_and_digest, expected_digest, open_regular_input, MAX_ARTIFACT_BYTES};
use serde::Serialize;
use std::path::Path;

pub use admission::{
    ComponentAdmission, EvidenceStatus, Finding, InspectionTarget, MissingEvidence,
    PackageAdmission, RecordedRelease,
};
pub use metadata::{
    Attestation, Kind as RecordKind, MetadataVerification, Verdict as MetadataVerdict,
};
pub use pe::PeMetadata;
pub use reference::ArtifactScope;

/// An identified embedded container and the application image within it.
/// Neither offset is an established device flash address.
#[derive(Debug, Serialize)]
pub struct EmbeddedImage {
    pub component: &'static str,
    pub container_file_offset: usize,
    pub container_bytes: usize,
    pub container_sha256: String,
    pub application_file_offset: usize,
    pub application_bytes: usize,
    pub application_sha256: String,
    pub matches_recorded_1649_application: bool,
}

/// A version response reconstructed from one exact, previously reviewed image.
/// This is neither installed-device readback nor an authenticated release label.
#[derive(Debug, Serialize)]
pub struct StaticVersionEvidence {
    pub component: &'static str,
    pub command: u8,
    pub response_version_hex: &'static str,
    pub handler_file_offset: usize,
    pub application_sha256: &'static str,
    pub basis: &'static str,
}

#[derive(Debug, Serialize)]
pub struct FirmwareInspection {
    pub bytes: u64,
    pub sha256: String,
    pub supplied_digest_matched: bool,
    /// Local research fingerprint, not a signed vendor compatibility assertion.
    pub recognized_reference: Option<&'static str>,
    pub pe: Option<PeMetadata>,
    pub embedded_images: Vec<EmbeddedImage>,
    pub static_version_evidence: Vec<StaticVersionEvidence>,
    pub vendor_authenticity_verified: bool,
    pub device_revision_compatibility_verified: bool,
    pub flashing_allowed: bool,
    pub admission: PackageAdmission,
    pub limitations: Vec<&'static str>,
}

/// Read a regular file (at most 32 MiB) once, inspecting the same bytes we hash.
/// Names/extensions are never used to determine identity or firmware versions.
pub fn inspect_firmware_file(
    path: &Path,
    expected_sha256: Option<&str>,
) -> Result<FirmwareInspection, String> {
    inspect_firmware_for_target(path, expected_sha256, InspectionTarget::default())
}

/// Verify one explicit sidecar against independent local policy. No package-provided keys.
pub fn inspect_with_release_record(
    path: &Path,
    expected_sha256: Option<&str>,
    target: InspectionTarget,
    record_path: &Path,
    loaders: Option<&[String; 3]>,
) -> Result<FirmwareInspection, String> {
    let mut report = inspect_firmware_for_target(path, expected_sha256, target)?;
    let verification = metadata::read_and_verify(record_path, &report, loaders)?;
    report.admission.record_verification(verification);
    Ok(report)
}

/// Compare optional caller-supplied target information without enumerating devices.
pub fn inspect_firmware_for_target(
    path: &Path,
    expected_sha256: Option<&str>,
    target: InspectionTarget,
) -> Result<FirmwareInspection, String> {
    let expected = expected_digest(expected_sha256)?;
    let mut file = open_regular_input(
        path,
        MAX_ARTIFACT_BYTES,
        "Inspection requires a regular file of at most 32 MiB",
    )?;
    let mut data = Vec::new();
    let (bytes, sha256) = copy_and_digest(&mut file, &mut data, MAX_ARTIFACT_BYTES)?;
    if expected.as_ref().is_some_and(|value| *value != sha256) {
        return Err("SHA-256 mismatch; artifact is not verified".into());
    }
    inspect_bytes(&data, bytes, sha256, expected.is_some(), target)
}

fn inspect_bytes(
    data: &[u8],
    bytes: u64,
    sha256: String,
    supplied_digest_matched: bool,
    target: InspectionTarget,
) -> Result<FirmwareInspection, String> {
    let pe = if data.starts_with(b"MZ") {
        Some(pe::parse(data)?)
    } else {
        None
    };
    let (scope, recognized_reference) = reference::identify(&sha256);
    let embedded_images = if sha256 == reference::SUPPORT_UPDATER_SHA256 {
        reference::inspect_images(data)?
    } else {
        Vec::new()
    };
    Ok(FirmwareInspection {
        bytes,
        admission: admission::assess(scope, &sha256, pe.is_some(), target),
        static_version_evidence: reference::version_evidence(&sha256),
        sha256,
        supplied_digest_matched,
        recognized_reference,
        pe,
        embedded_images,
        vendor_authenticity_verified: false,
        device_revision_compatibility_verified: false,
        flashing_allowed: false,
        limitations: vec![
            "Fingerprints identify recorded bytes; they do not authenticate a vendor signature.",
            "ZIP contents are not parsed by this command. Unknown files are not firmware-validated.",
            "Static version evidence, when present, describes only the hashed image; installed versions, PCB/bootloader compatibility and recovery are not verified by inspection.",
            "The archived prefixes include resident loader code. Application slices alone do not describe the complete recovery-critical storage.",
            "No live update transport, bootloader transition or firmware write is implemented.",
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filenames_and_self_hashes_never_authorize_firmware() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("GMMK_3_PRO_HE_ISO_75_FW_v104-200-101.zip");
        std::fs::write(&path, b"not firmware").unwrap();
        let report = inspect_firmware_file(&path, None).unwrap();
        assert!(report.recognized_reference.is_none());
        assert!(report.embedded_images.is_empty());
        assert!(report.static_version_evidence.is_empty());
        let verified = inspect_firmware_file(&path, Some(&report.sha256)).unwrap();
        assert!(verified.supplied_digest_matched);
        assert!(!verified.flashing_allowed);
        assert!(!verified.vendor_authenticity_verified);
        assert!(!verified.device_revision_compatibility_verified);
        assert_eq!(std::fs::read(&path).unwrap(), b"not firmware");
        assert!(inspect_firmware_file(&path, Some(&"0".repeat(64))).is_err());
    }

    #[test]
    fn malformed_package_and_matching_self_hash_do_not_create_bindings() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("GMMK_3_PRO_HE_ISO_75_FW_v104-200-101.zip");
        for input in [b"PK\x03\x04broken".as_slice(), b"replacement image", b""] {
            std::fs::write(&file, input).unwrap();
            let own_hash = crate::firmware::plan::digest(input);
            let inspected = inspect_firmware_file(&file, Some(&own_hash)).unwrap();
            assert!(inspected.supplied_digest_matched);
            assert_eq!(
                inspected.admission.structure.status,
                EvidenceStatus::Unknown
            );
            assert_eq!(
                inspected.admission.provenance.status,
                EvidenceStatus::Unknown
            );
            assert!(inspected.admission.components.is_empty());
            assert!(!inspected.admission.execution_authorized);
        }
        std::fs::write(&file, b"MZ").unwrap();
        assert!(inspect_firmware_file(&file, None).is_err());
    }

    #[test]
    fn malformed_digest_missing_file_and_large_file_fail_cleanly() {
        assert!(
            inspect_firmware_file(Path::new("/not-an-artifact"), Some("bad"))
                .unwrap_err()
                .contains("64 hexadecimal")
        );
        assert!(inspect_firmware_file(Path::new("/not-an-artifact"), None).is_err());
        let file = tempfile::NamedTempFile::new().unwrap();
        file.as_file().set_len(MAX_ARTIFACT_BYTES + 1).unwrap();
        assert!(inspect_firmware_file(file.path(), None).is_err());
        let dir = tempfile::tempdir().unwrap();
        assert!(inspect_firmware_file(dir.path(), None).is_err());
    }
}
