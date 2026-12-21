// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
#![cfg_attr(test, allow(dead_code))]
use crate::backend::{CliCommand, DeviceDescriptor, DeviceSnapshot};

pub(super) enum JobTask {
    Discover,
    Preset(DeviceDescriptor, glospace_core::presets::Preset, u8, u8),
    ReadSelection(DeviceDescriptor),
    Refresh(DeviceDescriptor),
    DiscoverFirmware(DeviceDescriptor),
    DownloadFirmware(DeviceDescriptor),
    Commands(DeviceDescriptor, Vec<CliCommand>),
}

pub(super) enum JobValue {
    Devices(Vec<DeviceDescriptor>),
    Snapshot(DeviceSnapshot),
    Selection(usize, usize),
    Message(String),
    FirmwareDiscovery(String, glospace_core::firmware::FirmwareDiscovery),
    FirmwareDownload(String, String),
}

pub(super) enum JobEffect {
    Discover,
    Refresh {
        device_id: String,
        connection_generation: u64,
    },
    ReadSelection {
        device_id: String,
        observation_generation: u64,
        editing_generation: u64,
    },
    Tool,
}

pub(super) struct JobFinished {
    pub(super) effect: JobEffect,
    pub(super) result: Result<JobValue, String>,
}
