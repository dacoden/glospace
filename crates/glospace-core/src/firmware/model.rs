// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FirmwareCheckStatus {
    NotChecked,
    UpToDate,
    UpdateAvailable,
    UnsupportedDevice,
    Offline,
    Error,
}

impl FirmwareCheckStatus {
    pub const fn label(self) -> &'static str {
        match self {
            Self::NotChecked => "Not checked",
            Self::UpToDate => "Up to date",
            Self::UpdateAvailable => "Update available",
            Self::UnsupportedDevice => "Unsupported device",
            Self::Offline => "Offline",
            Self::Error => "Check failed",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FirmwareComponentStatus {
    pub component: String,
    pub current: String,
    pub latest: Option<String>,
    pub update_available: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FirmwareUpdateReport {
    pub status: FirmwareCheckStatus,
    pub model: String,
    pub product_id: Option<String>,
    pub compatibility: String,
    pub manifest_url: String,
    pub components: Vec<FirmwareComponentStatus>,
    pub message: String,
}

#[cfg(feature = "firmware-check")]
#[derive(Debug, Deserialize)]
pub(super) struct VersionsManifest {
    #[serde(rename = "Keyboard", default)]
    pub(super) keyboards: Vec<FirmwareManifestEntry>,
}

#[cfg(feature = "firmware-check")]
#[derive(Debug, Deserialize)]
pub(super) struct FirmwareManifestEntry {
    pub(super) name: String,
    #[serde(rename = "productId")]
    pub(super) product_id: String,
    pub(super) version_device: Option<String>,
    pub(super) version_rf: Option<String>,
    pub(super) version_led: Option<String>,
    #[serde(rename = "downloadPath")]
    pub(super) download_path: Option<String>,
}
