// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
//! Read-only hardware observations, separate from user-editable profiles.
use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObservedDevice {
    pub id: String,
    pub path: String,
    /// Physical layout from the supported USB model, not a hardware layout query.
    #[serde(default)]
    pub hardware_layout: String,
    /// Layout selected in the active saved profile; never inferred from input events.
    #[serde(default)]
    pub configured_layout: Option<String>,
    /// True only after an input notification agreed with a feature-report query.
    #[serde(default)]
    pub notifications_confirmed: bool,
    /// Matching local assignment only; never means the preset was applied.
    #[serde(default)]
    pub assigned_preset_id: Option<String>,
    #[serde(default)]
    pub assigned_lighting_preset_id: Option<String>,
    pub profile: Option<u8>,
    pub layer: Option<u8>,
    pub state: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MonitorStatus {
    pub observed_at: u64,
    pub devices: Vec<ObservedDevice>,
}

pub fn unix_seconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

impl MonitorStatus {
    pub fn write(&self) -> Result<(), String> {
        let directory = glospace_protocol::runtime_directory().map_err(|e| e.to_string())?;
        let mut file = tempfile::NamedTempFile::new_in(&directory).map_err(|e| e.to_string())?;
        serde_json::to_writer(file.as_file_mut(), self).map_err(|e| e.to_string())?;
        file.persist(directory.join("monitor.json"))
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn read() -> Result<Option<Self>, String> {
        let path = glospace_protocol::runtime_directory()
            .map_err(|e| e.to_string())?
            .join("monitor.json");
        let file = match std::fs::File::open(path) {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error.to_string()),
        };
        use std::io::Read;
        let mut data = Vec::new();
        file.take(65537)
            .read_to_end(&mut data)
            .map_err(|e| e.to_string())?;
        if data.len() > 65536 {
            return Err("Monitor status is too large".into());
        }
        let status: Self = serde_json::from_slice(&data).map_err(|e| e.to_string())?;
        if unix_seconds().saturating_sub(status.observed_at) > 60 {
            return Ok(None);
        }
        Ok(Some(status))
    }
}
