// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
#[cfg(feature = "firmware-check")]
use super::VersionsManifest;
use super::{
    FirmwareCheckStatus, FirmwareComponentStatus, FirmwareUpdateReport, FIRMWARE_COMPATIBILITY,
    FIRMWARE_PRODUCT_ID, GLORIOUS_FIRMWARE_MANIFEST_URL,
};
use crate::backend::DeviceDescriptor;
use glospace_protocol::{FirmwareVersions, PRODUCT_ID, VENDOR_ID};

pub fn compatible_firmware_product_id(device: &DeviceDescriptor) -> Option<&'static str> {
    (device.vendor_id == VENDOR_ID
        && device.product_id == PRODUCT_ID
        && device.device_type == "keyboard"
        && device.layout.eq_ignore_ascii_case("ISO"))
    .then_some(FIRMWARE_PRODUCT_ID)
}

pub(super) fn current_components(current: FirmwareVersions) -> Vec<FirmwareComponentStatus> {
    [
        ("Keyboard", current.keyboard),
        ("Radio", current.radio),
        ("LED", current.led),
    ]
    .into_iter()
    .map(|(component, version)| FirmwareComponentStatus {
        component: component.to_owned(),
        current: format!("{version:04X}"),
        latest: None,
        update_available: false,
    })
    .collect()
}

pub(super) fn base_report(
    device: &DeviceDescriptor,
    current: FirmwareVersions,
) -> FirmwareUpdateReport {
    FirmwareUpdateReport {
        status: FirmwareCheckStatus::Error,
        model: device.name.clone(),
        product_id: compatible_firmware_product_id(device).map(str::to_owned),
        compatibility: FIRMWARE_COMPATIBILITY.to_owned(),
        manifest_url: GLORIOUS_FIRMWARE_MANIFEST_URL.to_owned(),
        components: current_components(current),
        message: String::new(),
    }
}

#[cfg(feature = "firmware-check")]
pub(super) fn parse_manifest_version(value: &str) -> Result<(u16, String), String> {
    let normalized = value
        .trim()
        .strip_prefix('v')
        .or_else(|| value.trim().strip_prefix('V'))
        .unwrap_or(value.trim())
        .trim_start_matches("0x")
        .trim_start_matches("0X");
    if normalized.is_empty() || normalized.len() > 4 {
        return Err(format!("unsupported firmware version `{value}`"));
    }
    let parsed = u16::from_str_radix(normalized, 16)
        .map_err(|_| format!("invalid firmware version `{value}`"))?;
    Ok((parsed, format!("{parsed:04X}")))
}

#[cfg(feature = "firmware-check")]
pub(super) fn evaluate_manifest(
    device: &DeviceDescriptor,
    current: FirmwareVersions,
    manifest: VersionsManifest,
) -> FirmwareUpdateReport {
    let mut report = base_report(device, current);
    let Some(product_id) = compatible_firmware_product_id(device) else {
        report.status = FirmwareCheckStatus::UnsupportedDevice;
        report.message = format!(
            "No firmware metadata mapping is defined for USB {:04X}:{:04X} ({})",
            device.vendor_id, device.product_id, device.layout
        );
        return report;
    };
    let mut matching = manifest
        .keyboards
        .into_iter()
        .filter(|entry| entry.product_id == product_id);
    let Some(entry) = matching.next() else {
        report.status = FirmwareCheckStatus::UnsupportedDevice;
        report.message = format!(
            "The official Glorious manifest does not list compatible metadata for {product_id}"
        );
        return report;
    };

    if matching.next().is_some() {
        report.status = FirmwareCheckStatus::Error;
        report.message = "Ambiguous duplicate model records in official firmware metadata".into();
        return report;
    }
    let latest_values = [
        ("Keyboard", entry.version_device.as_deref()),
        ("Radio", entry.version_rf.as_deref()),
        ("LED", entry.version_led.as_deref()),
    ];
    for (component, latest) in latest_values {
        let Some(latest) = latest else {
            report.status = FirmwareCheckStatus::Error;
            report.message = format!(
                "The official manifest entry for {} has no {component} version",
                entry.name
            );
            return report;
        };
        let (latest_numeric, latest_display) = match parse_manifest_version(latest) {
            Ok(version) => version,
            Err(error) => {
                report.status = FirmwareCheckStatus::Error;
                report.message = format!("Invalid {component} metadata: {error}");
                return report;
            }
        };
        let component_status = report
            .components
            .iter_mut()
            .find(|status| status.component == component)
            .expect("all firmware components are initialized");
        let current_numeric = u16::from_str_radix(&component_status.current, 16)
            .expect("current versions are formatted from u16");
        component_status.latest = Some(latest_display);
        component_status.update_available = latest_numeric > current_numeric;
    }

    let updates = report
        .components
        .iter()
        .filter(|component| component.update_available)
        .map(|component| component.component.as_str())
        .collect::<Vec<_>>();
    if updates.is_empty() {
        report.status = FirmwareCheckStatus::UpToDate;
        report.message = format!(
            "No newer firmware is listed in the published manifest for {}",
            entry.name
        );
    } else {
        report.status = FirmwareCheckStatus::UpdateAvailable;
        report.message = format!(
            "Newer {} firmware is available for {}",
            updates.join(", "),
            entry.name
        );
    }
    report
}
