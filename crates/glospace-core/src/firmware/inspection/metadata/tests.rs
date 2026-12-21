// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::firmware::{inspect_firmware_for_target, InspectionTarget};
use ring::{
    rand::SystemRandom,
    signature::{Ed25519KeyPair, KeyPair},
};

const EXAMPLE: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../docs/fixtures/release-metadata/review.record"
));
const NOW: u64 = 1800000000;
fn loaders() -> [String; 3] {
    ["keyboard-L1", "radio-L1", "led-L1"].map(String::from)
}

fn inspected() -> FirmwareInspection {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/fixtures/release-metadata/artifact.txt");
    inspect_firmware_for_target(
        &path,
        None,
        InspectionTarget {
            product_id: Some("fixture-board".into()),
            pcb_revision: Some("rev-A".into()),
        },
    )
    .unwrap()
}

// Test-only ephemeral authority, never the demo signer's private key. Fixed policy time.
fn ephemeral() -> (Root, Ed25519KeyPair) {
    let der = Ed25519KeyPair::generate_pkcs8(&SystemRandom::new()).unwrap();
    let pair = Ed25519KeyPair::from_pkcs8(der.as_ref()).unwrap();
    let root = Root {
        public_key: pair.public_key().as_ref().try_into().unwrap(),
        ..ROOTS[0]
    };
    (root, pair)
}

fn sign(body: &[u8], key: &Ed25519KeyPair) -> Vec<u8> {
    let sig = key.sign(&[DOMAIN, body].concat());
    let hex: String = sig.as_ref().iter().map(|b| format!("{b:02x}")).collect();
    [hex.as_bytes(), b"\n", body].concat()
}

#[test]
fn external_test_vector_is_a_review_only_and_does_not_supply_recovery_evidence() {
    let report = inspected();
    let v = verify(EXAMPLE, &report, Some(&loaders()), ROOTS, NOW);
    assert_eq!(v.outcome, Verdict::MatchedOfflineRecord);
    assert!(v.signature_verified && v.image_bindings_matched && v.caller_target_matched);
    assert_eq!(
        v.trusted_record.as_ref().unwrap().kind,
        Kind::CompatibilityReview
    );
    assert!(
        !report.flashing_allowed
            && !report.admission.execution_authorized
            && !report.vendor_authenticity_verified
    );
    assert_eq!(
        report.admission.recovery_readiness.status,
        super::super::EvidenceStatus::Unknown
    );
}

#[test]
fn signature_and_key_scope_are_independent() {
    let (root, key) = ephemeral();
    let (_, body, _) = decode(EXAMPLE).unwrap();
    let signed = sign(body, &key);
    let r = inspected();
    for (roots, outcome, signature_ok) in [
        (vec![ROOTS[0]], Verdict::InvalidSignature, false),
        (vec![], Verdict::UnknownSigner, false),
        (vec![root, root], Verdict::AmbiguousRoot, false),
        (
            vec![Root {
                revoked: true,
                ..root
            }],
            Verdict::RevokedRoot,
            true,
        ),
        (
            vec![Root {
                valid_until: NOW,
                ..root
            }],
            Verdict::OutsideValidity,
            true,
        ),
        (
            vec![Root {
                valid_from: NOW + 1,
                ..root
            }],
            Verdict::OutsideValidity,
            true,
        ),
        (
            vec![Root {
                kind: Kind::ManufacturerRelease,
                ..root
            }],
            Verdict::UnauthorizedScope,
            true,
        ),
        (
            vec![Root {
                kind: Kind::CommunityRelease,
                ..root
            }],
            Verdict::UnauthorizedScope,
            true,
        ),
    ] {
        let v = verify(&signed, &r, Some(&loaders()), &roots, NOW);
        assert_eq!(v.outcome, outcome);
        assert_eq!(v.signature_verified, signature_ok);
        assert!(v.trusted_record.is_none());
    }
    let mut modified = EXAMPLE.to_vec();
    let index = modified.windows(9).position(|w| w == b"fixture-1").unwrap();
    modified[index + 8] = b'2';
    assert_eq!(
        verify(&modified, &r, None, ROOTS, NOW).outcome,
        Verdict::InvalidSignature
    );
}

#[test]
fn correctly_signed_conflicts_do_not_override_independent_inventory() {
    let (root, key) = ephemeral();
    let inspected = inspected();
    type Case = (fn(&mut Attestation), Verdict);
    let cases: &[Case] = &[
        (|r| r.schema = 2, Verdict::UnsupportedSchema),
        (|r| r.signer.push('x'), Verdict::UnknownSigner),
        (|r| r.product.push('x'), Verdict::UnauthorizedScope),
        (
            |r| r.artifact_publisher = "Glorious".into(),
            Verdict::UnauthorizedScope,
        ),
        (
            |r| r.kind = Kind::ManufacturerRelease,
            Verdict::UnauthorizedScope,
        ),
        (|r| r.pcb = "rev-B".into(), Verdict::BoardProfileConflict),
        (
            |r| r.components[1].loader = "other-L1".into(),
            Verdict::BoardProfileConflict,
        ),
        (
            |r| r.components[0].controller = "other-core".into(),
            Verdict::BoardProfileConflict,
        ),
        (|r| r.components.swap(0, 1), Verdict::InventoryConflict),
        (
            |r| r.components[0].sha256 = "0".repeat(64),
            Verdict::InventoryConflict,
        ),
        (
            |r| r.components[1].version = "0104".into(),
            Verdict::InventoryConflict,
        ),
        (
            |r| {
                r.components[2].application_start += 2;
                r.components[2].application_end += 2;
            },
            Verdict::InventoryConflict,
        ),
        (|r| r.components[2].length += 1, Verdict::Malformed),
        (|r| r.release.push('x'), Verdict::InventoryConflict),
        (
            |r| r.constraints.independent_recovery = false,
            Verdict::MissingConstraint,
        ),
        (
            |r| r.constraints.calibration = false,
            Verdict::MissingConstraint,
        ),
        (|r| r.valid_until = NOW, Verdict::OutsideValidity),
    ];
    for &(change, expected) in cases {
        let (mut r, _, _) = decode(EXAMPLE).unwrap();
        change(&mut r);
        let sidecar = sign(&serde_json::to_vec(&r).unwrap(), &key);
        let v = verify(&sidecar, &inspected, Some(&loaders()), &[root], NOW);
        assert_eq!(v.outcome, expected);
        assert!(!v.caller_target_matched);
    }
}

#[test]
fn changed_artifact_and_new_self_hash_cannot_inherit_the_key_scope() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("changed.txt");
    let bytes = b"keyboard fixture\nradio fixture\nLED fixture\n";
    std::fs::write(&path, bytes).unwrap();
    let new_hash = crate::firmware::plan::digest(bytes);
    let inspected =
        inspect_firmware_for_target(&path, Some(&new_hash), InspectionTarget::default()).unwrap();
    let v = verify(EXAMPLE, &inspected, None, ROOTS, NOW);
    assert!(v.signature_verified);
    assert_eq!(v.outcome, Verdict::ArtifactMismatch);
    let (root, key) = ephemeral();
    let (mut r, _, _) = decode(EXAMPLE).unwrap();
    r.artifact_sha256 = new_hash;
    let v = verify(
        &sign(&serde_json::to_vec(&r).unwrap(), &key),
        &inspected,
        None,
        &[root],
        NOW,
    );
    assert_eq!(v.outcome, Verdict::UnauthorizedScope);
}

#[test]
fn unknown_duplicate_and_ambiguous_fields_fail_even_with_valid_signatures() {
    let (root, key) = ephemeral();
    let report = inspected();
    let (_, bytes, _) = decode(EXAMPLE).unwrap();
    let body = std::str::from_utf8(bytes).unwrap();
    for modified in [
        body.replace("\"schema\":1", "\"schema\":1,\"schema\":1"),
        body.replace(
            "\"schema\":1",
            "\"schema\":1,\"public_key\":\"self-issued\"",
        ),
        body.replace(
            "\"loader\":\"led-L1\"",
            "\"loader\":\"led-L1\",\"loader\":\"other\"",
        ),
        body.replace("\"pcb\":\"rev-A\"", "\"pcb\":\"*\""),
        body.replace("\"resident_loaders\":true,", ""),
        format!("{body}\n{body}"),
        format!(" {body}"),
    ] {
        assert_eq!(
            verify(
                &sign(modified.as_bytes(), &key),
                &report,
                None,
                &[root],
                NOW
            )
            .outcome,
            Verdict::Malformed
        );
    }
    for bytes in [&EXAMPLE[..127], &vec![0; MAX_RECORD as usize + 1]] {
        assert_eq!(
            verify(bytes, &report, None, ROOTS, NOW).outcome,
            Verdict::Malformed
        );
    }
}

#[test]
fn supplied_target_never_substitutes_for_physical_observation() {
    let mut report = inspected();
    let mut wrong = loaders();
    wrong[2] = "led-L2".into();
    assert_eq!(
        verify(EXAMPLE, &report, Some(&wrong), ROOTS, NOW).outcome,
        Verdict::TargetConflict
    );
    assert_eq!(
        verify(EXAMPLE, &report, None, ROOTS, NOW).outcome,
        Verdict::TargetUnknown
    );
    report.admission.requested_target.pcb_revision = Some("rev-B".into());
    assert_eq!(
        verify(EXAMPLE, &report, Some(&loaders()), ROOTS, NOW).outcome,
        Verdict::TargetConflict
    );
    report.admission.requested_target.pcb_revision = None;
    assert_eq!(
        verify(EXAMPLE, &report, Some(&loaders()), ROOTS, NOW).outcome,
        Verdict::TargetUnknown
    );
    assert!(!report.device_revision_compatibility_verified);
}

#[test]
fn independent_stock_review_cannot_supply_a_missing_exact_board_profile() {
    // Use the archived catalog projection, not proprietary data or a real review key.
    use crate::firmware::inspection::{admission, reference};
    let mut inspected = inspected();
    inspected.sha256 = reference::SUPPORT_ZIP_SHA256.into();
    inspected.admission = admission::assess(
        ArtifactScope::SupportZip,
        &inspected.sha256,
        false,
        InspectionTarget::default(),
    );
    let (mut root, key) = ephemeral();
    root.product = crate::firmware::FIRMWARE_PRODUCT_ID;
    root.publisher = "Glorious";
    root.artifact_pin = Some(reference::SUPPORT_ZIP_SHA256);
    let (mut r, _, _) = decode(EXAMPLE).unwrap();
    r.release = "v104-200-101".into();
    r.product = root.product.into();
    r.artifact_publisher = root.publisher.into();
    r.artifact_sha256 = inspected.sha256.clone();
    for (signed, known) in r.components.iter_mut().zip(&inspected.admission.components) {
        signed.length = known.application_bytes;
        signed.sha256 = known.application_sha256.into();
        signed.version = known.version_hex.into();
        signed.application_start = known.linked_application_range.start;
        signed.application_end = known.linked_application_range.end;
    }
    let verdict = |r: &Attestation| {
        verify(
            &sign(&serde_json::to_vec(r).unwrap(), &key),
            &inspected,
            None,
            &[root],
            NOW,
        )
    };
    let v = verdict(&r);
    assert_eq!(v.outcome, Verdict::BoardProfileUnavailable);
    assert!(v.signature_verified && v.image_bindings_matched);
    assert_eq!(
        v.trusted_record.as_ref().unwrap().kind,
        Kind::CompatibilityReview
    );
    assert!(
        !v.local_board_profile_matched
            && !inspected.vendor_authenticity_verified
            && !inspected.flashing_allowed
    );
    r.components[0].version = "0104".into();
    assert_eq!(verdict(&r).outcome, Verdict::InventoryConflict);
    r.components[0].version = "0103".into();
    let wrong_loaders = std::array::from_fn(|_| "other-loader".to_string());
    let conflict = verify(
        &sign(&serde_json::to_vec(&r).unwrap(), &key),
        &inspected,
        Some(&wrong_loaders),
        &[root],
        NOW,
    );
    assert_eq!(conflict.outcome, Verdict::TargetConflict);
    assert!(conflict.image_bindings_matched && !conflict.local_board_profile_matched);
    inspected.admission.record_verification(conflict);
    assert!(inspected
        .admission
        .blockers
        .iter()
        .any(|b| b.code == "trusted-release-evidence"));
    assert!(!inspected.admission.execution_authorized);
    inspected.admission.record_verification(v);
    assert!(!inspected
        .admission
        .blockers
        .iter()
        .any(|b| b.code == "trusted-release-evidence"));
    for code in [
        "revision-and-loader",
        "independent-recovery",
        "physical-transport-unavailable",
    ] {
        assert!(inspected.admission.blockers.iter().any(|b| b.code == code));
    }
    assert_eq!(
        inspected.admission.authenticity.status,
        super::super::EvidenceStatus::Unknown
    );
    assert!(!inspected.admission.execution_authorized);
}
