// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
//! Reviewed offsets and research fingerprints for one package. Offsets are file coordinates.
use super::{EmbeddedImage, StaticVersionEvidence};
use crate::firmware::plan::{digest, Component, ImagePin, COMPONENT_ORDER};

pub(super) const SUPPORT_UPDATER_SHA256: &str =
    "a9d24533310adb949a59aeab23557263251cbcc178c4b7fb2c22b7df1ddb6de4";
pub(super) const SUPPORT_ZIP_SHA256: &str =
    "0e3cf9b944eb66209ae95a1c5f91484e6ff4171ef61e9be09e8efa5ce0dd3b0e";

pub(super) struct Application {
    pub label: &'static str,
    pub pin: ImagePin,
    pub container_start: usize,
    pub prefix_bytes: usize,
    pub container_sha256: &'static str,
    pub version: &'static str,
    pub query: u8,
    pub handler: usize,
    pub version_source: &'static str,
}

pub(super) const APPLICATIONS: [Application; 3] = [
    Application {
        label: "Keyboard (usb.bin)",
        container_start: 0x13a4d4c,
        prefix_bytes: 0x5000,
        container_sha256: "8dee3fee690d9ad41d66dcaa96705901848113d5fadc5104a1f5be335f964d34",
        pin: ImagePin {
            component: Component::Keyboard,
            bytes: 13928,
            sha256: "6c50085dc20b7b45558e2108635254afbac387976ba73901ba7ac8cfc6ac78e3",
        },
        version: "0103",
        query: 0xf0,
        handler: 0xaae,
        version_source: "F0 response stores in the archived KB application.",
    },
    Application {
        label: "RF (rf.bin)",
        container_start: 0x13754ec,
        prefix_bytes: 0x10000,
        container_sha256: "7ec750fb1a69506cd011d668f0a3ade8f15401b9476b2ad3ac725e538b495a38",
        pin: ImagePin {
            component: Component::Radio,
            bytes: 129120,
            sha256: "128c2fd0a85ffca196d2b698f28f6ece86f5a615e7fe5c39fc4797c5b6f985c9",
        },
        version: "0200",
        query: 0x80,
        handler: 0x9058,
        version_source: "RF reply stores 00 02 in its ordinary 80 handler.",
    },
    Application {
        label: "LED (mled.bin)",
        container_start: 0x135cf0a,
        prefix_bytes: 0x10000,
        container_sha256: "4f51302ce49bc42e6f4a97e7b08c2f054cb9370ccb80a1d0da8f663a1f3ef8a5",
        pin: ImagePin {
            component: Component::Led,
            bytes: 34272,
            sha256: "50111406fc894119ee88329408a5d6f987329ab0a8c7743fd1011cf274e93593",
        },
        version: "0101",
        query: 0xae,
        handler: 0x760,
        version_source: "LED reply builder stores 01 01 for the bridged AE query.",
    },
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ArtifactScope {
    SupportZip,
    SupportUpdater,
    RecordedContainer,
    RecordedApplication,
    SupportingFile,
    Unrecognized,
}

pub(super) fn identify(hash: &str) -> (ArtifactScope, Option<&'static str>) {
    use ArtifactScope::*;
    let (scope, label) = match hash {
        SUPPORT_UPDATER_SHA256 => (
            SupportUpdater,
            "Support package: ROYUAN Upgrade Tool 1.0.12",
        ),
        SUPPORT_ZIP_SHA256 => (
            SupportZip,
            "Support ZIP named v104-200-101 (filename versions are not image versions)",
        ),
        "56891ea92290f59ed607a898abbf90902507e689fe6073c9799189ed26cb112a" => {
            (SupportingFile, "Support package: iot_driver.exe")
        }
        "f811ba8b2a134594286c9e3af51f47a2fece406a115643234c4568f9d35eac06" => {
            (SupportingFile, "Support package: support_config.json")
        }
        "86daa12495ae1afc645925f2ab3d4831a4b98dc5bd6ac56a7012ed2b62b8a9b9" => {
            (SupportingFile, "Support package: hall_mode.json")
        }
        _ => {
            for app in &APPLICATIONS {
                if hash == app.pin.sha256 {
                    return (RecordedApplication, Some(app.label));
                }
                if hash == app.container_sha256 {
                    return (
                        RecordedContainer,
                        Some("Recorded embedded container; unresolved prefix data"),
                    );
                }
            }
            return (Unrecognized, None);
        }
    };
    (scope, Some(label))
}

impl Application {
    pub(super) fn updater_application_offset(&self) -> usize {
        self.container_start + self.prefix_bytes
    }

    /// Base of the app in the actual inspected file. ZIP offsets are intentionally absent.
    fn local_offset(&self, hash: &str) -> Option<usize> {
        if hash == SUPPORT_UPDATER_SHA256 {
            Some(self.updater_application_offset())
        } else if hash == self.container_sha256 {
            Some(self.prefix_bytes)
        } else if hash == self.pin.sha256 {
            Some(0)
        } else {
            None
        }
    }

    pub(super) fn represented_by(&self, hash: &str) -> bool {
        hash == SUPPORT_ZIP_SHA256 || self.local_offset(hash).is_some()
    }
}

pub(super) fn version_evidence(hash: &str) -> Vec<StaticVersionEvidence> {
    APPLICATIONS
        .iter()
        .filter_map(|app| {
            let base = app.local_offset(hash)?;
            Some(StaticVersionEvidence {
                component: match app.pin.component {
                    Component::Keyboard => "Keyboard",
                    Component::Radio => "RF",
                    Component::Led => "LED",
                },
                command: app.query,
                response_version_hex: app.version,
                handler_file_offset: base + app.handler,
                application_sha256: app.pin.sha256,
                basis: app.version_source,
            })
        })
        .collect()
}

pub(super) fn inspect_images(data: &[u8]) -> Result<Vec<EmbeddedImage>, String> {
    APPLICATIONS
        .iter()
        .zip(COMPONENT_ORDER)
        .map(|(app, role)| {
            let start = app.container_start;
            let end = app.updater_application_offset() + app.pin.bytes;
            let container = data.get(start..end).ok_or("Truncated embedded container")?;
            let application = &container[app.prefix_bytes..];
            let container_sha256 = digest(container);
            let application_sha256 = digest(application);
            if container_sha256 != app.container_sha256
                || !app
                    .pin
                    .matches(role, application.len(), &application_sha256)
            {
                return Err("Recorded embedded image fingerprint mismatch".into());
            }
            Ok(EmbeddedImage {
                component: app.label,
                container_file_offset: start,
                container_bytes: container.len(),
                container_sha256,
                application_file_offset: app.updater_application_offset(),
                application_bytes: application.len(),
                application_sha256,
                matches_recorded_1649_application: true,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn version_evidence_uses_coordinates_in_the_supplied_file() {
        let updater = version_evidence(SUPPORT_UPDATER_SHA256);
        assert_eq!(updater.len(), 3);
        for (index, app) in APPLICATIONS.iter().enumerate() {
            assert_eq!(
                updater[index].handler_file_offset,
                app.updater_application_offset() + app.handler
            );
            for (hash, offset) in [
                (app.container_sha256, app.prefix_bytes),
                (app.pin.sha256, 0),
            ] {
                let findings = version_evidence(hash);
                assert_eq!(findings.len(), 1);
                assert_eq!(findings[0].handler_file_offset, offset + app.handler);
                assert_eq!(findings[0].application_sha256, app.pin.sha256);
            }
        }
        assert!(version_evidence(SUPPORT_ZIP_SHA256).is_empty());
        assert!(version_evidence("v104-200-101").is_empty());
    }
    #[test]
    fn truncated_or_changed_containers_are_rejected() {
        assert!(inspect_images(&[]).is_err());
        let fake = vec![0; 0x13a4d4c + 0x8668];
        assert!(inspect_images(&fake)
            .unwrap_err()
            .contains("fingerprint mismatch"));
        assert_eq!(identify(&"0".repeat(64)).0, ArtifactScope::Unrecognized);
    }
}
