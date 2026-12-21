// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
use super::compatibility::{base_report, compatible_firmware_product_id, evaluate_manifest};
use super::{
    FirmwareCheckStatus, FirmwareUpdateReport, VersionsManifest, GLORIOUS_FIRMWARE_MANIFEST_URL,
};
use crate::backend::DeviceDescriptor;
use glospace_protocol::FirmwareVersions;
use reqwest::blocking::Client;
use std::io::Read;
use std::sync::OnceLock;
use std::time::Duration;
static CLIENT: OnceLock<Result<Client, String>> = OnceLock::new();

pub(super) fn http_client() -> Result<&'static Client, String> {
    CLIENT
        .get_or_init(|| {
            Client::builder()
                .connect_timeout(Duration::from_secs(5))
                .timeout(Duration::from_secs(10))
                .user_agent("GloSpace firmware-check/0.1")
                .https_only(true)
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .map_err(|e| e.to_string())
        })
        .as_ref()
        .map_err(Clone::clone)
}

pub(super) fn fetch_manifest() -> Result<VersionsManifest, String> {
    let response = http_client()?
        .get(GLORIOUS_FIRMWARE_MANIFEST_URL)
        .send()
        .and_then(|response| response.error_for_status())
        .map_err(|e| e.to_string())?;
    parse_manifest(response)
}

fn parse_manifest(reader: impl Read) -> Result<VersionsManifest, String> {
    let mut bytes = Vec::new();
    reader
        .take(1_048_577)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() > 1_048_576 {
        return Err("firmware manifest exceeds 1 MiB".into());
    }
    serde_json::from_slice(&bytes).map_err(|e| e.to_string())
}

pub(super) fn request_failure_status(is_connect: bool, is_timeout: bool) -> FirmwareCheckStatus {
    if is_connect || is_timeout {
        FirmwareCheckStatus::Offline
    } else {
        FirmwareCheckStatus::Error
    }
}

pub fn check_firmware_updates(
    device: &DeviceDescriptor,
    current: FirmwareVersions,
) -> FirmwareUpdateReport {
    check_firmware_updates_at(device, current, GLORIOUS_FIRMWARE_MANIFEST_URL)
}

fn check_firmware_updates_at(
    device: &DeviceDescriptor,
    current: FirmwareVersions,
    manifest_url: &str,
) -> FirmwareUpdateReport {
    if compatible_firmware_product_id(device).is_none() {
        return evaluate_manifest(
            device,
            current,
            VersionsManifest {
                keyboards: Vec::new(),
            },
        );
    }

    let mut report = base_report(device, current);
    let client = match http_client() {
        Ok(client) => client,
        Err(error) => {
            report.status = FirmwareCheckStatus::Error;
            report.message = format!("Unable to initialize firmware check: {error}");
            return report;
        }
    };
    let response = match client.get(manifest_url).send() {
        Ok(response) => response,
        Err(error) => {
            report.status = request_failure_status(error.is_connect(), error.is_timeout());
            report.message = if report.status == FirmwareCheckStatus::Offline {
                format!("Unable to reach the Glorious firmware service: {error}")
            } else {
                format!("Firmware request failed: {error}")
            };
            return report;
        }
    };
    let response = match response.error_for_status() {
        Ok(response) => response,
        Err(error) => {
            report.status = FirmwareCheckStatus::Error;
            report.message = format!("Glorious firmware service returned an error: {error}");
            return report;
        }
    };
    let manifest = match parse_manifest(response) {
        Ok(manifest) => manifest,
        Err(error) => {
            report.status = FirmwareCheckStatus::Error;
            report.message = format!("Glorious firmware metadata was invalid: {error}");
            return report;
        }
    };
    evaluate_manifest(device, current, manifest)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn metadata_reader_bounds_memory_and_rejects_invalid_json() {
        assert!(parse_manifest(&b"not json"[..]).is_err());
        assert!(parse_manifest(std::io::repeat(b' '))
            .unwrap_err()
            .contains("1 MiB"));
        assert!(parse_manifest(&br#"{"Keyboard":[]}"#[..]).is_ok());
    }
}
