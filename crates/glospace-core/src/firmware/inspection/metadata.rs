// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
//! Read-only release attestations. No device handle, plan constructor or signing API.
mod policy;
#[cfg(test)]
mod tests;

use super::{ArtifactScope, FirmwareInspection};
use crate::firmware::plan::{Component, ImagePin};
use policy::{Root, FIXTURE_HASH, FIXTURE_IMAGES, ROOTS};
use ring::signature::{UnparsedPublicKey, ED25519};
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

const DOMAIN: &[u8] = b"GloSpace release record v1\0";
const MAX_RECORD: u64 = 16 * 1024;

#[derive(Debug, Copy, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    ManufacturerRelease,
    CompatibilityReview,
    CommunityRelease,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Attestation {
    schema: u32,
    kind: Kind,
    release: String,
    issuer: String,
    signer: String,
    artifact_publisher: String,
    artifact_sha256: String,
    product: String,
    pcb: String,
    valid_from: u64,
    valid_until: u64,
    components: [SignedComponent; 3],
    constraints: Constraints,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct SignedComponent {
    role: Component,
    controller: String,
    loader: String,
    length: usize,
    sha256: String,
    application_start: usize,
    application_end: usize,
    version: String,
}

impl SignedComponent {
    fn matches(&self, pin: ImagePin, start: usize, end: usize, version: &str) -> bool {
        pin.matches(self.role, self.length, &self.sha256)
            && self.application_start == start
            && self.application_end == end
            && self.version == version
    }
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Constraints {
    independent_recovery: bool,
    resident_loaders: bool,
    boot_markers: bool,
    calibration: bool,
    provisioning: bool,
    recovery_bridges: bool,
}

impl Constraints {
    fn complete(&self) -> bool {
        self.independent_recovery
            && self.resident_loaders
            && self.boot_markers
            && self.calibration
            && self.provisioning
            && self.recovery_bridges
    }
}

#[derive(Debug, Serialize, Copy, Clone, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum Verdict {
    MatchedOfflineRecord,
    Malformed,
    UnsupportedSchema,
    UnknownSigner,
    AmbiguousRoot,
    InvalidSignature,
    RevokedRoot,
    OutsideValidity,
    UnauthorizedScope,
    MissingConstraint,
    ArtifactMismatch,
    InventoryUnavailable,
    InventoryConflict,
    BoardProfileUnavailable,
    BoardProfileConflict,
    TargetUnknown,
    TargetConflict,
}

#[derive(Debug, Serialize)]
pub struct MetadataVerification {
    pub outcome: Verdict,
    pub signature_verified: bool,
    /// Only populated after signature, validity and independent signer scope checks.
    pub trusted_record: Option<Attestation>,
    pub fixture_only_authority: bool,
    pub image_bindings_matched: bool,
    pub local_board_profile_matched: bool,
    pub caller_target_matched: bool,
}

impl MetadataVerification {
    fn empty() -> Self {
        Self {
            outcome: Verdict::Malformed,
            signature_verified: false,
            trusted_record: None,
            fixture_only_authority: false,
            image_bindings_matched: false,
            local_board_profile_matched: false,
            caller_target_matched: false,
        }
    }
}

pub(super) fn read_and_verify(
    path: &Path,
    inspected: &FirmwareInspection,
    loaders: Option<&[String; 3]>,
) -> Result<MetadataVerification, String> {
    let file = super::open_regular_input(
        path,
        MAX_RECORD,
        "Release record must be a regular file of at most 16 KiB",
    )?;
    let mut bytes = Vec::new();
    file.take(MAX_RECORD + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| "Cannot establish verifier time")?
        .as_secs();
    Ok(verify(&bytes, inspected, loaders, ROOTS, now))
}

fn decode(bytes: &[u8]) -> Option<(Attestation, &[u8], [u8; 64])> {
    if bytes.len() as u64 > MAX_RECORD || bytes.get(128) != Some(&b'\n') {
        return None;
    }
    let mut signature = [0u8; 64];
    for (out, pair) in signature.iter_mut().zip(bytes[..128].as_chunks::<2>().0) {
        if !pair
            .iter()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(b))
        {
            return None;
        }
        *out = u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()?;
    }
    let body = &bytes[129..];
    let record: Attestation = serde_json::from_slice(body).ok()?;
    // A single v1 representation: typed objects, all fields present, ordered, no
    // aliases, duplicate keys, alternate array forms, numeric spellings or trailing bytes.
    if serde_json::to_vec(&record).ok()? != body {
        return None;
    }
    Some((record, body, signature))
}

fn identifier(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
}

fn lower_hex(s: &str, width: usize) -> bool {
    s.len() == width
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn inventory(inspected: &FirmwareInspection, r: &Attestation) -> Result<(), Verdict> {
    if inspected.sha256 == FIXTURE_HASH {
        if r.product != "fixture-board" || r.release != "fixture-1" {
            return Err(Verdict::InventoryConflict);
        }
        if !r
            .components
            .iter()
            .zip(FIXTURE_IMAGES)
            .all(|(c, (pin, v))| c.matches(pin, 4096, 4096 + pin.bytes, v))
        {
            return Err(Verdict::InventoryConflict);
        }
    } else {
        let a = &inspected.admission;
        if !matches!(
            a.scope,
            ArtifactScope::SupportZip | ArtifactScope::SupportUpdater
        ) || a.components.len() != 3
        {
            return Err(Verdict::InventoryUnavailable);
        }
        let release = a
            .recorded_release
            .as_ref()
            .ok_or(Verdict::InventoryUnavailable)?;
        if r.product != release.product_id || r.release != release.label {
            return Err(Verdict::InventoryConflict);
        }
        for (c, known) in r.components.iter().zip(&a.components) {
            let pin = ImagePin {
                component: known.component,
                bytes: known.application_bytes,
                sha256: known.application_sha256,
            };
            if !c.matches(
                pin,
                known.linked_application_range.start,
                known.linked_application_range.end,
                known.version_hex,
            ) {
                return Err(Verdict::InventoryConflict);
            }
        }
    }
    Ok(())
}

fn authenticate(
    bytes: &[u8],
    roots: &[Root],
    now: u64,
    result: &mut MetadataVerification,
) -> Result<Attestation, Verdict> {
    let (r, body, signature) = decode(bytes).ok_or(Verdict::Malformed)?;
    if r.schema != 1 {
        return Err(Verdict::UnsupportedSchema);
    }
    if ![
        &r.release,
        &r.issuer,
        &r.signer,
        &r.artifact_publisher,
        &r.product,
        &r.pcb,
    ]
    .into_iter()
    .all(|s| identifier(s))
        || !lower_hex(&r.artifact_sha256, 64)
        || !r.components.iter().all(|c| {
            identifier(&c.controller)
                && identifier(&c.loader)
                && lower_hex(&c.sha256, 64)
                && lower_hex(&c.version, 4)
                && c.length != 0
                && c.application_end.checked_sub(c.application_start) == Some(c.length)
        })
        || r.valid_from >= r.valid_until
    {
        return Err(Verdict::Malformed);
    }
    let mut keys = roots
        .iter()
        .filter(|k| k.signer == r.signer && k.issuer == r.issuer);
    let key = keys.next().ok_or(Verdict::UnknownSigner)?;
    if keys.next().is_some() {
        return Err(Verdict::AmbiguousRoot);
    }
    UnparsedPublicKey::new(&ED25519, key.public_key)
        .verify(&[DOMAIN, body].concat(), &signature)
        .map_err(|_| Verdict::InvalidSignature)?;
    result.signature_verified = true;
    if key.revoked {
        return Err(Verdict::RevokedRoot);
    }
    if !(key.valid_from..key.valid_until).contains(&now)
        || !(r.valid_from..r.valid_until).contains(&now)
    {
        return Err(Verdict::OutsideValidity);
    }
    if key.kind != r.kind
        || key.publisher != r.artifact_publisher
        || key.product != r.product
        || key.artifact_pin.is_some_and(|pin| pin != r.artifact_sha256)
        || (r.kind != Kind::CompatibilityReview && r.issuer != r.artifact_publisher)
    {
        return Err(Verdict::UnauthorizedScope);
    }
    result.fixture_only_authority = key.artifact_pin == Some(FIXTURE_HASH);
    Ok(r)
}

fn check_bindings(
    r: &Attestation,
    inspected: &FirmwareInspection,
    loaders: Option<&[String; 3]>,
    result: &mut MetadataVerification,
) -> Result<(), Verdict> {
    if !r.constraints.complete() {
        return Err(Verdict::MissingConstraint);
    }
    if inspected.sha256 != r.artifact_sha256 {
        return Err(Verdict::ArtifactMismatch);
    }
    inventory(inspected, r)?;
    result.image_bindings_matched = true;
    match policy::board_matches(&r.product, &r.pcb, &r.components) {
        None => {}
        Some(false) => return Err(Verdict::BoardProfileConflict),
        Some(true) => result.local_board_profile_matched = true,
    }
    let target = &inspected.admission.requested_target;
    if target
        .product_id
        .as_ref()
        .is_some_and(|id| id != &r.product)
        || target
            .pcb_revision
            .as_ref()
            .is_some_and(|rev| rev != &r.pcb)
        || loaders.is_some_and(|ids| ids.iter().zip(&r.components).any(|(id, c)| id != &c.loader))
    {
        return Err(Verdict::TargetConflict);
    }
    // A missing local board profile cannot erase a known target contradiction.
    if !result.local_board_profile_matched {
        return Err(Verdict::BoardProfileUnavailable);
    }
    if target.product_id.is_none() || target.pcb_revision.is_none() || loaders.is_none() {
        return Err(Verdict::TargetUnknown);
    }
    result.caller_target_matched = true;
    Ok(())
}

fn verify(
    bytes: &[u8],
    inspected: &FirmwareInspection,
    loaders: Option<&[String; 3]>,
    roots: &[Root],
    now: u64,
) -> MetadataVerification {
    let mut result = MetadataVerification::empty();
    let checked = authenticate(bytes, roots, now, &mut result).and_then(|record| {
        let bindings = check_bindings(&record, inspected, loaders, &mut result);
        result.trusted_record = Some(record);
        bindings
    });
    result.outcome = checked.err().unwrap_or(Verdict::MatchedOfflineRecord);
    result
}
