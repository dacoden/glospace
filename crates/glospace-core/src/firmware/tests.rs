// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::backend::DeviceDescriptor;
use glospace_protocol::{FirmwareVersions, PRODUCT_ID, VENDOR_ID};

fn supported_device() -> DeviceDescriptor {
    DeviceDescriptor {
        id: "test".to_owned(),
        path: "/dev/null".to_owned(),
        name: "Glorious GMMK 3 PRO HE 75%".to_owned(),
        device_type: "keyboard".to_owned(),
        layout: "ISO".to_owned(),
        vendor_id: VENDOR_ID,
        product_id: PRODUCT_ID,
    }
}

fn manifest(device: &str, radio: &str, led: &str) -> VersionsManifest {
    serde_json::from_str(&format!(
            r#"{{"Keyboard":[{{"name":"Test board","productId":"{FIRMWARE_PRODUCT_ID}","version_device":"{device}","version_rf":"{radio}","version_led":"{led}"}}]}}"#
        ))
        .unwrap()
}

#[test]
fn exact_usb_model_maps_to_official_product_record() {
    assert_eq!(
        compatible_firmware_product_id(&supported_device()),
        Some(FIRMWARE_PRODUCT_ID)
    );
}

#[test]
fn component_versions_report_available_updates() {
    let report = evaluate_manifest(
        &supported_device(),
        FirmwareVersions {
            keyboard: 0x0103,
            radio: 0x0100,
            led: 0x0100,
        },
        manifest("0103", "0200", "0101"),
    );
    assert_eq!(report.status, FirmwareCheckStatus::UpdateAvailable);
    assert!(!report.components[0].update_available);
    assert!(report.components[1].update_available);
    assert!(report.components[2].update_available);
}

#[test]
fn equal_component_versions_are_up_to_date() {
    let report = evaluate_manifest(
        &supported_device(),
        FirmwareVersions {
            keyboard: 0x0103,
            radio: 0x0200,
            led: 0x0101,
        },
        manifest("0103", "0200", "0101"),
    );
    assert_eq!(report.status, FirmwareCheckStatus::UpToDate);
    assert!(report
        .components
        .iter()
        .all(|component| !component.update_available));
}

#[test]
fn unmatched_device_is_cleanly_unsupported() {
    let mut device = supported_device();
    device.product_id = 0xFFFF;
    let report = evaluate_manifest(
        &device,
        FirmwareVersions {
            keyboard: 0,
            radio: 0,
            led: 0,
        },
        manifest("0103", "0200", "0101"),
    );
    assert_eq!(report.status, FirmwareCheckStatus::UnsupportedDevice);
}

#[test]
fn connection_and_timeout_failures_are_offline() {
    assert_eq!(
        request_failure_status(true, false),
        FirmwareCheckStatus::Offline
    );
    assert_eq!(
        request_failure_status(false, true),
        FirmwareCheckStatus::Offline
    );
    assert_eq!(
        request_failure_status(false, false),
        FirmwareCheckStatus::Error
    );
}

#[test]
fn invalid_manifest_version_is_reported_as_check_error() {
    let report = evaluate_manifest(
        &supported_device(),
        FirmwareVersions {
            keyboard: 0,
            radio: 0,
            led: 0,
        },
        manifest("invalid", "0200", "0101"),
    );
    assert_eq!(report.status, FirmwareCheckStatus::Error);
}

#[test]
fn duplicate_official_model_records_are_ambiguous() {
    let mut data = manifest("0103", "0200", "0101");
    data.keyboards
        .extend(manifest("0104", "0200", "0101").keyboards);
    let report = evaluate_manifest(
        &supported_device(),
        FirmwareVersions {
            keyboard: 0,
            radio: 0,
            led: 0,
        },
        data,
    );
    assert_eq!(report.status, FirmwareCheckStatus::Error);
    assert!(report.message.contains("duplicate"));
}
