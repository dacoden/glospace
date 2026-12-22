// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
use crate::ProcessLock;
use crate::{
    calculate_checksum, report::log_report, GmmkError, CORE_READ_DELAY_MS, CORE_WRITE_DELAY_MS,
    PRODUCT_ID, REPORT_ID_0, TARGET_INTERFACE, TARGET_USAGE, TARGET_USAGE_PAGE, VENDOR_ID,
    VISUALIZATION_INTERFACE,
};
use hidapi::{DeviceInfo, HidApi, HidDevice};
use std::ffi::CString;
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SupportedDevice {
    pub instance_id: String,
    pub path: String,
    pub name: String,
    pub device_type: String,
    pub layout: String,
    pub vendor_id: u16,
    pub product_id: u16,
}

fn stable_device_identity(path: &str, serial_number: Option<&str>) -> String {
    if let Some(serial_number) = serial_number.filter(|serial| !serial.is_empty()) {
        return serial_number.to_owned();
    }

    #[cfg(target_os = "linux")]
    if let Some(parent) = usb_parent(path) {
        if let Some(location) = parent.file_name() {
            return format!("usb-{}", location.to_string_lossy());
        }
    }

    path.to_owned()
}

// Include maintenance commands and direct callers. An explicit path
// disambiguates two distinct boards, never two owners of the same identity.
fn unique_target<'a>(
    devices: &'a [SupportedDevice],
    path: Option<&str>,
) -> Result<&'a SupportedDevice, GmmkError> {
    let candidate = devices
        .iter()
        .find(|d| path.is_none_or(|p| d.path == p))
        .ok_or_else(|| match path {
            None => GmmkError::InterfaceNotFound,
            Some(p) => GmmkError::InvalidDevicePath(p.to_owned()),
        })?;
    if (path.is_none() && devices.len() != 1)
        || devices
            .iter()
            .filter(|d| d.path == candidate.path || d.instance_id == candidate.instance_id)
            .count()
            != 1
    {
        return Err(GmmkError::AmbiguousDevice);
    }
    Ok(candidate)
}

// The product string and the layout used by the editor are not USB evidence.
fn configuration_interface(vid: u16, pid: u16, interface: i32, page: u16, usage: u16) -> bool {
    (vid, pid, interface, page, usage)
        == (
            VENDOR_ID,
            PRODUCT_ID,
            TARGET_INTERFACE,
            TARGET_USAGE_PAGE,
            TARGET_USAGE,
        )
}

fn observable(info: &DeviceInfo) -> bool {
    configuration_interface(
        info.vendor_id(),
        info.product_id(),
        info.interface_number(),
        info.usage_page(),
        info.usage(),
    )
}

pub struct GmmkDevice {
    pub(crate) versions: crate::firmware::SessionVersions,
    pub(crate) device: HidDevice,
    pub(crate) visualization_device: Option<HidDevice>,
    path: String,
    generation: std::path::PathBuf,
    pub(crate) journal: crate::transaction::Journal,
    _transaction: ProcessLock,
}

impl GmmkDevice {
    pub fn supported_devices(api: &HidApi) -> Vec<SupportedDevice> {
        api.device_list()
            .filter(|device| observable(device))
            .map(|device| {
                let path = device.path().to_string_lossy().into_owned();
                let identity = stable_device_identity(&path, device.serial_number());
                SupportedDevice {
                    instance_id: format!("{VENDOR_ID:04x}:{PRODUCT_ID:04x}:{identity}"),
                    path,
                    name: "Glorious GMMK 3 PRO HE 75%".to_owned(),
                    device_type: "keyboard".to_owned(),
                    layout: "ISO".to_owned(),
                    vendor_id: VENDOR_ID,
                    product_id: PRODUCT_ID,
                }
            })
            .collect()
    }

    pub fn open(api: &HidApi) -> Result<Self, GmmkError> {
        Self::open_path_with_policy(api, None, true)
    }

    /// Manual clients allow a short background observation to finish.
    pub fn open_path(api: &HidApi, path: &str) -> Result<Self, GmmkError> {
        Self::open_path_with_policy(api, Some(path), true)
    }

    /// Background observers yield immediately to an existing transaction.
    pub fn try_open_path(api: &HidApi, path: &str) -> Result<Self, GmmkError> {
        Self::open_path_with_policy(api, Some(path), false)
    }

    fn open_path_with_policy(
        api: &HidApi,
        path: Option<&str>,
        manual: bool,
    ) -> Result<Self, GmmkError> {
        let devices = Self::supported_devices(api);
        let selected = unique_target(&devices, path)?;
        let path = selected.path.as_str();
        let requested =
            CString::new(path).map_err(|_| GmmkError::InvalidDevicePath(path.to_owned()))?;
        let target = api
            .device_list()
            .find(|device| device.path() == requested.as_c_str())
            .ok_or_else(|| GmmkError::InvalidDevicePath(path.to_owned()))?;
        if !observable(target) {
            return Err(GmmkError::InvalidDevicePath(path.to_owned()));
        }

        let link =
            sysfs_device_link(path).ok_or_else(|| GmmkError::InvalidDevicePath(path.into()))?;
        let generation = link
            .canonicalize()
            .map_err(|_| GmmkError::InvalidDevicePath(path.into()))?;
        let lock_name = selected.instance_id.as_str();
        let transaction = if manual {
            ProcessLock::acquire_manual_transaction(lock_name)?
        } else {
            ProcessLock::acquire(lock_name)?
        };
        let journal = crate::transaction::Journal::open(lock_name, &generation, manual)?;
        check_instance(path, &link, &generation)?;
        let device = target.open_device(api)?;
        let visualization_device = if crate::MANUAL_CONFIGURATION {
            input_device(api, target).and_then(|candidate| candidate.open_device(api).ok())
        } else {
            None
        };
        check_instance(path, &link, &generation)?;
        Ok(Self {
            versions: Default::default(),
            device,
            visualization_device,
            path: path.to_owned(),
            generation,
            journal,
            _transaction: transaction,
        })
    }

    pub(crate) fn check_connection(&self) -> Result<(), GmmkError> {
        self.journal.healthy()?;
        let link = sysfs_device_link(&self.path)
            .ok_or_else(|| GmmkError::InvalidDevicePath(self.path.clone()))?;
        check_instance(&self.path, &link, &self.generation)
    }

    /// The caller validates intent and owns the lease through every report and check.
    pub fn submit<T>(
        &self,
        target: crate::Target,
        action: impl FnOnce() -> Result<T, String>,
    ) -> Result<T, String> {
        crate::require_manual_configuration()?;
        self.journal.run(target, || {
            let value = action()?;
            self.check_connection().map_err(|e| e.to_string())?;
            Ok(value)
        })
    }

    /// Narrow an existing submission and bind its diagnostic assessment to
    /// the same connection. No HID exchange. The legacy manual policy stays
    /// separate from qualification for any future distribution.
    pub fn restrict_to_shared_solid(
        &self,
        expected: crate::solid::SharedSolid,
    ) -> Result<(), String> {
        let observation = self.version_evidence().map_err(|e| e.to_string())?;
        self.journal
            .restrict_solid(expected.qualification(observation))
            .map_err(|e| e.to_string())
    }

    /// Candidate release path for one shared Solid. Needs the reviewed labels
    /// on this connection, the expected active pair and a settled save. Any
    /// other outcome after submission stays a durable stop. One report, no
    /// retry, no follow-up. `observe` receives classified events, never keys.
    pub fn submit_settled_solid(
        &self,
        pair: (u8, u8),
        expected: crate::solid::SharedSolid,
        mut observe: impl FnMut(crate::supervised::PassiveReport),
    ) -> Result<(), String> {
        use crate::solid::{SaveDecision, SaveWindow};
        use crate::supervised::PassiveReport;
        crate::require_manual_configuration()?;
        let text = |e: GmmkError| e.to_string();
        if self.version_evidence().map_err(text)? != crate::VersionEvidence::SupportPackageMatch {
            return Err("Reviewed firmware labels not observed on this connection".into());
        }
        let input = self
            .visualization_device
            .as_ref()
            .ok_or_else(|| text(GmmkError::VisualizationInterfaceNotFound))?;
        let mut read = |wait: Duration| {
            let mut raw = [0; 64];
            let wait = wait.as_nanos().div_ceil(1_000_000).min(i32::MAX as u128) as i32;
            let length = input
                .read_timeout(&mut raw, wait)
                .map_err(|e| e.to_string())?;
            let report = (length > 0).then(|| PassiveReport::classify(&raw[..length]));
            if let Some(report) = report.filter(|r| !matches!(r, PassiveReport::OtherReport(_))) {
                observe(report);
            }
            Ok((Instant::now(), report))
        };
        self.submit(crate::Target::Pair(pair.0, pair.1), || {
            let response = self.get_profile().map_err(text)?;
            if response.len() != 65 || Self::parse_profile_response(&response).ok() != Some(pair) {
                return Err("Active profile and layer differ from the request".into());
            }
            self.restrict_to_shared_solid(expected)?;
            self.journal.require_settling();
            // After the pair check, so a switch in between ends the attempt.
            let mut window = SaveWindow::open(Instant::now());
            if window.run(Instant::now(), &mut read)? != SaveDecision::Submit {
                return Err("No quiet interval before submission".into());
            }
            self.send_feature(expected.payload()).map_err(text)?;
            window.submitted(Instant::now());
            match window.run(Instant::now(), &mut read)? {
                SaveDecision::Settled(settled) => self.journal.settle(settled),
                _ => return Err("Save not seen to settle".into()),
            }
            Ok(())
        })
    }

    pub(crate) fn send_query(&self, payload: &[u8; 64]) -> Result<(), GmmkError> {
        self.journal.begin_query()?;
        if !matches!(payload[0], 0x85 | 0xf0 | 0x80 | 0xae) {
            return Err(GmmkError::Coordination("Unexpected query".into()));
        }
        let mut report = [0; 65];
        report[1..].copy_from_slice(payload);
        self.transfer(&report, CORE_WRITE_DELAY_MS)
    }

    pub(crate) fn send_feature(&self, payload: &[u8]) -> Result<(), GmmkError> {
        self.send_feature_with_delay(payload, CORE_WRITE_DELAY_MS)
    }

    /// Reads a feature report of the requested length using report ID 0.
    pub(crate) fn read_feature(&self, length: usize) -> Result<Vec<u8>, GmmkError> {
        if length == 0 || length > 264 {
            return Err(GmmkError::ReportTooLarge(length));
        }

        let mut report = vec![0u8; length];
        report[0] = REPORT_ID_0;

        self.check_connection()?;
        let bytes = self.device.get_feature_report(&mut report)?;

        crate::report::log_received("RX", &report[..bytes.min(report.len())]);

        thread::sleep(Duration::from_millis(CORE_READ_DELAY_MS));
        if bytes > report.len() {
            return Err(GmmkError::ReportTooLarge(bytes));
        }
        self.check_connection()?;
        report.truncate(bytes);
        Ok(report)
    }

    fn transfer(&self, report: &[u8], delay_ms: u64) -> Result<(), GmmkError> {
        self.check_connection()?;
        log_report(report);
        self.device.send_feature_report(report)?;
        thread::sleep(Duration::from_millis(delay_ms));
        self.check_connection()
    }

    pub(crate) fn send_feature_with_delay(
        &self,
        payload: &[u8],
        delay_ms: u64,
    ) -> Result<(), GmmkError> {
        crate::require_manual_configuration().map_err(|s| GmmkError::Coordination(s.into()))?;
        if payload.len() >= 264 {
            return Err(GmmkError::ReportTooLarge(payload.len() + 1));
        }

        let mut storage = [0u8; 264];
        storage[1..payload.len() + 1].copy_from_slice(payload);
        let report = &storage[..payload.len() + 1];

        self.journal.before_send(payload)?;
        let result = self
            .transfer(report, delay_ms)
            .and_then(|_| self.journal.after_send());
        if result.is_err() {
            self.journal.poison();
        }
        result
    }

    pub fn reset(&self) -> Result<(), GmmkError> {
        let mut payload = [0u8; 64];

        payload[0] = 2; // 0x02
        payload[7] = calculate_checksum(&payload[0..7]);

        self.send_feature(&payload)
    }
}

fn sysfs_device_link(path: &str) -> Option<std::path::PathBuf> {
    let name = Path::new(path).file_name()?;
    Some(Path::new("/sys/class/hidraw").join(name).join("device"))
}

fn check_instance(path: &str, link: &Path, expected: &Path) -> Result<(), GmmkError> {
    if link.canonicalize().ok().as_deref() != Some(expected) {
        return Err(GmmkError::InvalidDevicePath(path.into()));
    }
    Ok(())
}

fn usb_parent(path: &str) -> Option<std::path::PathBuf> {
    let device = sysfs_device_link(path)?.canonicalize().ok()?;
    device
        .ancestors()
        .find(|ancestor| {
            ancestor.join("idVendor").is_file() && ancestor.join("idProduct").is_file()
        })
        .map(Path::to_path_buf)
}

/// Never guess an input endpoint belonging to another physical keyboard.
pub(crate) fn input_device<'a>(api: &'a HidApi, target: &DeviceInfo) -> Option<&'a DeviceInfo> {
    let parent = usb_parent(&target.path().to_string_lossy());
    let serial = target.serial_number().filter(|serial| !serial.is_empty());
    let mut matches = api.device_list().filter(|candidate| {
        if candidate.vendor_id() != target.vendor_id()
            || candidate.product_id() != target.product_id()
            || candidate.interface_number() != VISUALIZATION_INTERFACE
            || candidate.usage_page() != TARGET_USAGE_PAGE
            || candidate.usage() != 1
        {
            return false;
        }
        if let Some(parent) = &parent {
            return usb_parent(&candidate.path().to_string_lossy()).as_ref() == Some(parent);
        }
        serial.is_some_and(|serial| candidate.serial_number() == Some(serial))
    });
    let candidate = matches.next()?;
    matches.next().is_none().then_some(candidate)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::symlink};

    #[test]
    fn model_match_alone_is_not_observable() {
        let matches = |v, p, i, page, usage| configuration_interface(v, p, i, page, usage);
        assert!(matches(0x342d, 0xe3f0, 2, 0xffff, 2));
        for (v, p, i, page, u) in [
            (0, 0xe3f0, 2, 0xffff, 2),
            (0x342d, 0xe3f4, 2, 0xffff, 2),
            (0x342d, 0xe3f0, 1, 0xffff, 2),
            (0x342d, 0xe3f0, 2, 1, 2),
            (0x342d, 0xe3f0, 2, 0xffff, 1),
        ] {
            assert!(!matches(v, p, i, page, u));
        }
    }

    #[test]
    fn maintenance_requires_one_unambiguous_endpoint() {
        let make = |id: &str, path: &str| SupportedDevice {
            instance_id: id.into(),
            path: path.into(),
            vendor_id: VENDOR_ID,
            product_id: PRODUCT_ID,
            layout: "ISO".into(),
            name: "test".into(),
            device_type: "keyboard".into(),
        };
        let boards = [make("A", "one"), make("B", "two")];
        assert!(unique_target(&boards, None).is_err());
        assert_eq!(unique_target(&boards, Some("two")).unwrap(), &boards[1]);
        assert!(unique_target(&boards, Some("alias")).is_err());
        assert!(unique_target(&boards[..1], None).is_ok());
        for other in [make("A", "two"), make("B", "one")] {
            assert!(unique_target(&[boards[0].clone(), other], Some("one")).is_err());
        }
    }

    #[test]
    fn waiting_client_rejects_disappearance_and_hidraw_path_reuse() {
        let dir = tempfile::tempdir().unwrap();
        let link = dir.path().join("device");
        let original = dir.path().join("generation-1");
        let replacement = dir.path().join("generation-2");
        fs::create_dir(&original).unwrap();
        fs::create_dir(&replacement).unwrap();
        symlink(original, &link).unwrap();
        let expected = link.canonicalize().unwrap();
        let check = || check_instance("fixture", &link, &expected);
        assert!(check().is_ok());
        fs::remove_file(&link).unwrap();
        assert!(matches!(check(), Err(GmmkError::InvalidDevicePath(_))));
        symlink(replacement, &link).unwrap();
        assert!(matches!(check(), Err(GmmkError::InvalidDevicePath(_))));
    }
}
