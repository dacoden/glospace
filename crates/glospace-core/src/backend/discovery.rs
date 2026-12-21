// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
use super::DeviceDescriptor;
#[cfg(feature = "firmware-check")]
use super::DeviceSnapshot;
#[cfg(feature = "firmware-check")]
use crate::firmware::check_firmware_updates;
use glospace_protocol::{FirmwareVersions, GmmkDevice};
use hidapi::HidApi;

pub fn discover_devices() -> Result<Vec<DeviceDescriptor>, String> {
    let api = HidApi::new().map_err(|error| format!("Unable to initialize HID: {error}"))?;
    Ok(GmmkDevice::supported_devices(&api)
        .into_iter()
        .map(DeviceDescriptor::from)
        .collect())
}

pub(super) fn open_device(api: &HidApi, path: Option<&str>) -> Result<GmmkDevice, String> {
    match path {
        Some(path) => GmmkDevice::open_path(api, path),
        None => GmmkDevice::open(api),
    }
    .map_err(|error| error.to_string())
}

pub fn read_active_profile(path: Option<&str>) -> Result<(usize, usize), String> {
    let api = HidApi::new().map_err(|error| format!("Unable to initialize HID: {error}"))?;
    let device = open_device(&api, path)?;
    let response = device.get_profile().map_err(|error| error.to_string())?;
    let (profile, layer) =
        GmmkDevice::parse_profile_response(&response).map_err(|error| error.to_string())?;
    Ok((profile as usize, layer as usize))
}

pub fn read_firmware(path: Option<&str>) -> Result<String, String> {
    let versions = read_firmware_versions(path)?;
    Ok(format_firmware_versions(versions))
}

pub fn format_firmware_versions(versions: FirmwareVersions) -> String {
    format!(
        "Keyboard firmware: KBv{:x}\nRadio firmware: RFv{:x}\nLED firmware: LEDv{:x}",
        versions.keyboard, versions.radio, versions.led
    )
}

pub fn read_firmware_versions(path: Option<&str>) -> Result<FirmwareVersions, String> {
    let api = HidApi::new().map_err(|error| format!("Unable to initialize HID: {error}"))?;
    let device = open_device(&api, path)?;
    device
        .get_firmware_versions()
        .map_err(|error| error.to_string())
}

#[cfg(feature = "firmware-check")]
pub fn read_device_snapshot(
    device_descriptor: &DeviceDescriptor,
) -> Result<DeviceSnapshot, String> {
    snapshot(device_descriptor, true)
}

#[cfg(feature = "firmware-check")]
pub fn read_hardware_snapshot(
    device_descriptor: &DeviceDescriptor,
) -> Result<DeviceSnapshot, String> {
    snapshot(device_descriptor, false)
}

#[cfg(feature = "firmware-check")]
fn snapshot(device_descriptor: &DeviceDescriptor, online: bool) -> Result<DeviceSnapshot, String> {
    let device = open_selected(device_descriptor)?;
    let response = device.get_profile().map_err(|error| error.to_string())?;
    let (profile, layer) =
        GmmkDevice::parse_profile_response(&response).map_err(|error| error.to_string())?;
    let versions = device
        .get_firmware_versions()
        .map_err(|error| error.to_string())?;
    drop(device); // Never hold a hardware transaction lock during network I/O.
    let firmware_update = if online {
        check_firmware_updates(device_descriptor, versions)
    } else {
        crate::firmware::unchecked_report(device_descriptor, versions)
    };
    Ok(DeviceSnapshot {
        active_profile: profile as usize,
        active_layer: layer as usize,
        firmware: format!(
            "Keyboard firmware: KBv{:x} | Radio firmware: RFv{:x} | LED firmware: LEDv{:x}",
            versions.keyboard, versions.radio, versions.led
        ),
        firmware_update,
    })
}

// A recycled hidraw path alone must not select the target of an earlier GUI job.
fn check_endpoint(expected: &DeviceDescriptor, devices: &[DeviceDescriptor]) -> Result<(), String> {
    let mut same = devices
        .iter()
        .filter(|d| d.id == expected.id || d.path == expected.path);
    if same.next() != Some(expected) || same.next().is_some() {
        return Err("Device disconnected, ambiguous or changed. Refresh and select again.".into());
    }
    Ok(())
}

pub(crate) fn open_selected(expected: &DeviceDescriptor) -> Result<GmmkDevice, String> {
    let api = HidApi::new().map_err(|e| e.to_string())?;
    let devices: Vec<_> = GmmkDevice::supported_devices(&api)
        .into_iter()
        .map(DeviceDescriptor::from)
        .collect();
    check_endpoint(expected, &devices)?;
    open_device(&api, Some(&expected.path))
}

pub fn selected_profile(expected: &DeviceDescriptor) -> Result<(usize, usize), String> {
    let reply = open_selected(expected)?
        .get_profile()
        .map_err(|e| e.to_string())?;
    if reply.len() != 65 {
        return Err("Incomplete active profile/layer report".into());
    }
    GmmkDevice::parse_profile_response(&reply)
        .map(|(p, l)| (p.into(), l.into()))
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn path_reuse_and_duplicate_identity_are_not_authority() {
        let d = DeviceDescriptor {
            id: "a".into(),
            path: "fixture".into(),
            name: "Keyboard".into(),
            device_type: "keyboard".into(),
            layout: "ISO".into(),
            vendor_id: 0x342d,
            product_id: 0xe3f0,
        };
        assert!(check_endpoint(&d, std::slice::from_ref(&d)).is_ok());
        let mut other = d.clone();
        other.id = "b".into();
        assert!(check_endpoint(&d, &[d.clone(), other.clone()]).is_err());
        assert!(check_endpoint(&d, &[other]).is_err());
        let mut moved = d.clone();
        moved.path = "other".into();
        assert!(check_endpoint(&d, std::slice::from_ref(&moved)).is_err());
        assert!(check_endpoint(&d, &[d.clone(), moved]).is_err());
    }
}
