// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
//! Official-source downloads only. No extraction, execution, bootloader or flashing API.
use super::{
    client::{fetch_manifest, http_client},
    compatibility::parse_manifest_version,
    compatible_firmware_product_id, FIRMWARE_COMPATIBILITY, GLORIOUS_FIRMWARE_MANIFEST_URL,
};
use crate::DeviceDescriptor;
use ring::digest::{Context, SHA256};
use serde::{Deserialize, Serialize};
use std::{
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    time::Duration,
};

// Exact model/update-ID mapping and firmware base URL from CORE's HE handler.
// Do not extrapolate these URLs to other models, layouts or revisions.
const FIRMWARE_URL: &str =
    "https://nyc3.digitaloceanspaces.com/gloriouscore/Glorious_Core/GMMK3_HE/1649.zip";
const UPDATER_URL: &str = "https://gloriouscore.nyc3.digitaloceanspaces.com/Glorious_Core/GMMK3_HE/Glorious_upgrade_tool.zip";
pub(super) const MAX_ARTIFACT_BYTES: u64 = 32 * 1024 * 1024;
const WARNING: &str = "Model mapping only: PCB/bootloader revision and vendor signature/hash are NOT verified. Downloads are research artifacts, NOT approved for flashing. Never execute the updater from GloSpace.";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ArtifactKind {
    Firmware,
    Updater,
}

#[derive(Debug, Clone, Serialize)]
pub struct FirmwareArtifact {
    pub kind: ArtifactKind,
    pub url: String,
    pub provenance: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct FirmwareDiscovery {
    pub product_id: String,
    pub compatibility: String,
    pub manifest_url: String,
    pub latest_components: Vec<(String, String)>,
    pub artifacts: Vec<FirmwareArtifact>,
    pub revision_verified: bool,
    pub vendor_integrity_verified: bool,
    pub flashing_allowed: bool,
    pub warning: String,
}

pub fn discover_firmware_artifacts(device: &DeviceDescriptor) -> Result<FirmwareDiscovery, String> {
    if !glospace_protocol::MANUAL_CONFIGURATION {
        return Err("Firmware archive research is unavailable in this alpha.".into());
    }
    let product = compatible_firmware_product_id(device)
        .ok_or("Unsupported device: no exact firmware model mapping")?;
    discovery_from_manifest(product, fetch_manifest()?)
}

fn discovery_from_manifest(
    product: &str,
    manifest: super::VersionsManifest,
) -> Result<FirmwareDiscovery, String> {
    let mut matches = manifest
        .keyboards
        .into_iter()
        .filter(|entry| entry.product_id == product);
    let entry = matches
        .next()
        .ok_or("Model missing from official firmware metadata")?;
    if matches.next().is_some() {
        return Err("Ambiguous model records in firmware metadata".into());
    }
    // Fail closed if Glorious changes the updater location. Do not follow arbitrary
    // links supplied by remote metadata, including another model's package.
    if entry.download_path.as_deref() != Some(UPDATER_URL) {
        return Err(
            "Official updater URL changed or is missing; review compatibility before downloading"
                .into(),
        );
    }
    let mut latest_components = Vec::new();
    for (name, value) in [
        ("Keyboard", entry.version_device),
        ("Radio", entry.version_rf),
        ("LED", entry.version_led),
    ] {
        let (_, version) =
            parse_manifest_version(&value.ok_or_else(|| format!("Missing {name} version"))?)?;
        latest_components.push((name.into(), version));
    }
    Ok(FirmwareDiscovery {
        product_id: product.into(), compatibility: FIRMWARE_COMPATIBILITY.into(),
        manifest_url: GLORIOUS_FIRMWARE_MANIFEST_URL.into(), latest_components,
        artifacts: vec![
            FirmwareArtifact { kind: ArtifactKind::Firmware, url: FIRMWARE_URL.into(), provenance: "CORE HE handler: exact model update ID 1649; archive version/revision is not authenticated by the manifest".into() },
            FirmwareArtifact { kind: ArtifactKind::Updater, url: UPDATER_URL.into(), provenance: "Exact product record's downloadPath in the live official manifest; Windows updater bundle, not a raw firmware image".into() },
        ],
        revision_verified: false, vendor_integrity_verified: false, flashing_allowed: false, warning: WARNING.into(),
    })
}

#[derive(Debug, Serialize)]
pub struct ArtifactReceipt {
    pub path: PathBuf,
    pub bytes: u64,
    pub sha256: String,
    pub expected_sha256_matched: bool,
    pub zip_header_present: bool,
    pub archive_contents_validated: bool,
    pub discovery: FirmwareDiscovery,
    pub artifact: FirmwareArtifact,
}

pub(super) fn expected_digest(value: Option<&str>) -> Result<Option<String>, String> {
    value
        .map(|value| {
            if value.len() != 64 || !value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
                return Err("Expected SHA-256 must contain exactly 64 hexadecimal digits".into());
            }
            Ok(value.to_ascii_lowercase())
        })
        .transpose()
}

pub(super) fn copy_and_digest(
    mut reader: impl Read,
    mut writer: impl Write,
    limit: u64,
) -> Result<(u64, String), String> {
    let mut context = Context::new(&SHA256);
    let mut buffer = [0u8; 32768];
    let mut size = 0u64;
    loop {
        let count = reader.read(&mut buffer).map_err(|e| e.to_string())?;
        if count == 0 {
            break;
        }
        size += count as u64;
        if size > limit {
            return Err("Firmware artifact exceeds the size limit".into());
        }
        writer
            .write_all(&buffer[..count])
            .map_err(|e| e.to_string())?;
        context.update(&buffer[..count]);
    }
    let digest = context
        .finish()
        .as_ref()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    Ok((size, digest))
}

/// Check the path before opening it, then check the descriptor we actually obtained.
/// On Unix, a FIFO substituted between those checks must never stall the inspector.
pub(super) fn open_regular_input(
    path: &Path,
    limit: u64,
    requirement: &str,
) -> Result<std::fs::File, String> {
    let check = |metadata: std::fs::Metadata| {
        if metadata.is_file() && metadata.len() <= limit {
            Ok(())
        } else {
            Err(requirement.to_owned())
        }
    };
    check(std::fs::metadata(path).map_err(|e| e.to_string())?)?;
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NONBLOCK | libc::O_NOCTTY);
    }
    let file = options.open(path).map_err(|e| e.to_string())?;
    check(file.metadata().map_err(|e| e.to_string())?)?;
    Ok(file)
}

fn verify_file(file: &mut std::fs::File, expected: &str) -> Result<u64, String> {
    file.seek(SeekFrom::Start(0)).map_err(|e| e.to_string())?;
    let mut signature = [0u8; 4];
    file.read_exact(&mut signature).map_err(|e| e.to_string())?;
    if signature != *b"PK\x03\x04" {
        return Err("Expected a ZIP archive; refusing the downloaded content".into());
    }
    file.seek(SeekFrom::Start(0)).map_err(|e| e.to_string())?;
    let (size, digest) = copy_and_digest(file, std::io::sink(), MAX_ARTIFACT_BYTES)?;
    if digest != expected {
        return Err("SHA-256 mismatch; artifact is not verified".into());
    }
    Ok(size)
}

/// Verify against an independently supplied hash. This is not vendor authentication.
pub fn verify_firmware_artifact(path: &Path, expected: &str) -> Result<u64, String> {
    let expected = expected_digest(Some(expected))?.ok_or("Expected SHA-256 is required")?;
    let mut file = open_regular_input(
        path,
        MAX_ARTIFACT_BYTES,
        "Verification requires a regular file of at most 32 MiB",
    )?;
    verify_file(&mut file, &expected)
}

pub fn download_firmware_artifact(
    device: &DeviceDescriptor,
    kind: ArtifactKind,
    destination: &Path,
    expected_sha256: Option<&str>,
) -> Result<ArtifactReceipt, String> {
    let expected = expected_digest(expected_sha256)?;
    // symlink_metadata catches dangling symlinks too; persist_noclobber closes the race.
    match std::fs::symlink_metadata(destination) {
        Ok(_) => return Err("Destination already exists; refusing to overwrite it".into()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.to_string()),
    }
    let discovery = discover_firmware_artifacts(device)?;
    let artifact = discovery
        .artifacts
        .iter()
        .find(|artifact| artifact.kind == kind)
        .cloned()
        .ok_or("No supported artifact of this kind")?;
    let response = http_client()?
        .get(&artifact.url)
        .timeout(Duration::from_secs(120))
        .header(reqwest::header::ACCEPT_ENCODING, "identity")
        .send()
        .and_then(|response| response.error_for_status())
        .map_err(|e| e.to_string())?;
    if !response.status().is_success() {
        return Err("Firmware server did not return success; redirects are not followed".into());
    }
    let length = response.content_length();
    if length.is_some_and(|length| length == 0 || length > MAX_ARTIFACT_BYTES) {
        return Err("Invalid firmware archive size".into());
    }
    let parent = destination
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let mut temporary = tempfile::NamedTempFile::new_in(parent).map_err(|e| e.to_string())?;
    let (bytes, sha256) = copy_and_digest(response, temporary.as_file_mut(), MAX_ARTIFACT_BYTES)?;
    if length.is_some_and(|length| length != bytes) {
        return Err("Truncated firmware download".into());
    }
    if expected
        .as_ref()
        .is_some_and(|expected| expected != &sha256)
    {
        return Err("Expected SHA-256 mismatch; download discarded".into());
    }
    temporary.as_file().sync_all().map_err(|e| e.to_string())?;
    verify_file(temporary.as_file_mut(), &sha256)?;
    temporary
        .persist_noclobber(destination)
        .map_err(|e| format!("Unable to save download without overwriting: {e}"))?;
    Ok(ArtifactReceipt {
        path: destination.to_path_buf(),
        bytes,
        sha256,
        expected_sha256_matched: expected.is_some(),
        zip_header_present: true,
        archive_contents_validated: false,
        discovery,
        artifact,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn metadata(url: &str) -> super::super::VersionsManifest {
        serde_json::from_value(serde_json::json!({"Keyboard": [{
            "name": "Test", "productId": super::super::FIRMWARE_PRODUCT_ID,
            "version_device": "0103", "version_rf": "0200", "version_led": "0101",
            "downloadPath": url,
        }]}))
        .unwrap()
    }

    #[test]
    fn discovery_fails_closed_for_changed_urls_missing_and_duplicate_models() {
        let product = super::super::FIRMWARE_PRODUCT_ID;
        let good = discovery_from_manifest(product, metadata(UPDATER_URL)).unwrap();
        assert!(!good.flashing_allowed);
        assert!(!good.revision_verified);
        assert!(!good.vendor_integrity_verified);
        assert_eq!(good.artifacts[0].url, FIRMWARE_URL);
        assert!(discovery_from_manifest("different-model", metadata(UPDATER_URL)).is_err());
        assert!(
            discovery_from_manifest(product, metadata("https://example.com/other.zip")).is_err()
        );
        let mut duplicate = metadata(UPDATER_URL);
        duplicate.keyboards.extend(metadata(UPDATER_URL).keyboards);
        assert!(discovery_from_manifest(product, duplicate).is_err());
        let mut missing_version = metadata(UPDATER_URL);
        missing_version.keyboards[0].version_led = None;
        assert!(discovery_from_manifest(product, missing_version).is_err());
    }

    #[test]
    fn interrupted_streams_fail_instead_of_returning_a_digest() {
        struct Interrupted;
        impl Read for Interrupted {
            fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
                Err(std::io::Error::new(
                    std::io::ErrorKind::UnexpectedEof,
                    "truncated",
                ))
            }
        }
        assert!(copy_and_digest(Interrupted, std::io::sink(), 1024).is_err());
    }
    #[test]
    fn digest_matches_known_sha256_and_stream_is_bounded() {
        let (size, digest) = copy_and_digest(&b"abc"[..], std::io::sink(), 3).unwrap();
        assert_eq!(size, 3);
        assert_eq!(
            digest,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert!(copy_and_digest(std::io::repeat(0), std::io::sink(), 1024).is_err());
        assert!(expected_digest(Some("1234")).is_err());
        assert!(expected_digest(Some(&"z".repeat(64))).is_err());
    }
    #[cfg(unix)]
    #[test]
    fn local_verification_rejects_a_fifo_as_nonregular() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("input.zip");
        assert!(std::process::Command::new("mkfifo")
            .arg(&path)
            .status()
            .unwrap()
            .success());
        // Keep a writer present so even a regression to a blocking open finishes the test.
        let _endpoint = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&path)
            .unwrap();
        let error = verify_firmware_artifact(&path, &"0".repeat(64)).unwrap_err();
        assert!(error.contains("regular file"), "{error}");
    }

    #[test]
    fn local_verification_rejects_corruption_and_non_zip_files() {
        let mut file = tempfile::NamedTempFile::new().unwrap();
        let (_, digest) =
            copy_and_digest(&b"PK\x03\x04test"[..], file.as_file_mut(), 1024).unwrap();
        assert_eq!(verify_file(file.as_file_mut(), &digest).unwrap(), 8);
        assert!(verify_file(file.as_file_mut(), &"0".repeat(64)).is_err());
        file.as_file_mut().seek(SeekFrom::Start(0)).unwrap();
        file.write_all(b"HTML").unwrap();
        assert!(verify_file(file.as_file_mut(), &digest).is_err());
    }
}
