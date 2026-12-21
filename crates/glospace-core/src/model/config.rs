// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
use super::{DeviceSettings, KeyboardLayout, ProfileSettings, CONFIG_VERSION, PROFILE_COUNT};
#[cfg(test)]
use super::{KeyPerformanceSettings, KeyTargetMode, LightingChoice};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};

const LEGACY_DEVICE_ID: &str = "342d:e3f0:legacy";
const MAX_CONFIG_BYTES: u64 = 4 * 1024 * 1024;

/// Presentation only. Stored outside devices and never used to construct reports.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Theme {
    #[default]
    System,
    Dark,
    Light,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PreviewRate {
    Disabled,
    #[default]
    Fps30,
    Fps60,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub theme: Theme,
    pub scale_percent: u16,
    pub compact: bool,
    pub preview_rate: PreviewRate,
    pub core_brightness: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            theme: Theme::System,
            scale_percent: 100,
            compact: false,
            preview_rate: PreviewRate::Fps30,
            core_brightness: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub version: u32,
    pub preferences: Preferences,
    #[serde(
        skip_serializing_if = "BTreeMap::is_empty",
        deserialize_with = "crate::presets::unique_map"
    )]
    pub macros: crate::macros::Library,
    pub devices: BTreeMap<String, DeviceSettings>,
    #[serde(deserialize_with = "crate::presets::unique_map")]
    pub presets: BTreeMap<String, crate::presets::Preset>,
    pub preset_assignments: BTreeMap<String, BTreeMap<u8, crate::presets::Assignment>>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub mapping_preset_assignments: BTreeMap<String, BTreeMap<u8, crate::presets::Assignment>>,
    pub lighting_preset_assignments: BTreeMap<String, BTreeMap<u8, crate::presets::Assignment>>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            version: CONFIG_VERSION,
            preferences: Preferences::default(),
            macros: Default::default(),
            devices: BTreeMap::new(),
            presets: crate::presets::starters(),
            preset_assignments: BTreeMap::new(),
            lighting_preset_assignments: BTreeMap::new(),
            mapping_preset_assignments: BTreeMap::new(),
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct LegacyAppConfig {
    selected_profile: usize,
    selected_layer: usize,
    profiles: Vec<ProfileSettings>,
}

impl AppConfig {
    pub fn normalize(&mut self) {
        self.version = CONFIG_VERSION;
        if !(80..=150).contains(&self.preferences.scale_percent) {
            self.preferences.scale_percent = 100;
        }
        for device in self.devices.values_mut() {
            device.normalize();
        }
    }

    pub fn ensure_device(&mut self, id: &str, layout: KeyboardLayout) -> &mut DeviceSettings {
        if !self.devices.contains_key(id) {
            if let Some(legacy) = self.devices.remove(LEGACY_DEVICE_ID) {
                if let Some(assignments) = self.mapping_preset_assignments.remove(LEGACY_DEVICE_ID)
                {
                    self.mapping_preset_assignments
                        .insert(id.to_owned(), assignments);
                }
                self.devices.insert(id.to_owned(), legacy);
                if let Some(assignments) = self.preset_assignments.remove(LEGACY_DEVICE_ID) {
                    self.preset_assignments.insert(id.to_owned(), assignments);
                }
                if let Some(assignments) = self.lighting_preset_assignments.remove(LEGACY_DEVICE_ID)
                {
                    self.lighting_preset_assignments
                        .insert(id.to_owned(), assignments);
                }
            } else {
                self.devices
                    .insert(id.to_owned(), DeviceSettings::new(layout));
            }
        }
        self.devices.get_mut(id).expect("device was inserted")
    }

    pub fn device(&self, id: &str) -> Option<&DeviceSettings> {
        self.devices.get(id)
    }

    pub fn device_mut(&mut self, id: &str) -> Option<&mut DeviceSettings> {
        self.devices.get_mut(id)
    }

    pub fn load(path: &Path) -> Result<Self, String> {
        Ok(Self::read_document(path)?
            .map(|(config, _, _)| config)
            .unwrap_or_default())
    }

    // Preserve the exact bytes that passed validation, before any normalization.
    fn read_document(path: &Path) -> Result<Option<(Self, String, u64)>, String> {
        let file = match fs::File::open(path) {
            Ok(file) => file,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            Err(error) => {
                return Err(format!(
                    "Unable to read profile config {}: {error}",
                    path.display()
                ));
            }
        };
        let mut serialized = String::new();
        file.take(MAX_CONFIG_BYTES + 1)
            .read_to_string(&mut serialized)
            .map_err(|error| format!("Unable to read {}: {error}", path.display()))?;
        if serialized.len() as u64 > MAX_CONFIG_BYTES {
            return Err("Profile config exceeds the 4 MiB safety limit".into());
        }
        let mut value = crate::presets::parse_unique_json(&serialized)
            .map_err(|error| format!("Invalid profile config {}: {error}", path.display()))?;
        let version = match value.get("version") {
            None if value.get("presets").is_some() || value.get("macros").is_some() => {
                return Err("Missing version on a library configuration".into());
            }
            None => 2,
            Some(v) => v
                .as_u64()
                .filter(|v| *v > 0)
                .ok_or("Invalid profile config version")?,
        };
        if version > u64::from(CONFIG_VERSION) {
            return Err(
                "Profile config was created by a newer GloSpace version; refusing to downgrade it"
                    .into(),
            );
        }
        // Never reinterpret a damaged library as a legacy single keyboard.
        let legacy = value.get("profiles").is_some();
        if legacy == value.get("devices").is_some()
            || (legacy
                && (version > 2 || value.get("presets").is_some() || value.get("macros").is_some()))
        {
            return Err("Profile config must contain devices or legacy profiles".into());
        }
        if version >= 3
            && (value.get("presets").is_none() || value.get("preset_assignments").is_none())
        {
            return Err("Config requires presets and preset_assignments".into());
        }
        if version >= 4 && value.get("lighting_preset_assignments").is_none() {
            return Err("Config requires lighting_preset_assignments".into());
        }
        // A truncated current file must not acquire invented contexts or
        // normalize a blocked rate into an allowed full-profile operation.
        if version == u64::from(CONFIG_VERSION) {
            for device in value["devices"]
                .as_object()
                .ok_or("Invalid device table")?
                .values()
            {
                // Legacy defaults intentionally repair missing settings. Applying
                // those repairs to current selectors could redirect apply-saved.
                let valid_index = |v: &serde_json::Value, count: usize| {
                    v.as_u64().is_some_and(|i| i < count as u64)
                };
                if !valid_index(&device["selected_profile"], PROFILE_COUNT)
                    || !valid_index(&device["selected_layer"], super::LAYER_COUNT)
                {
                    return Err("Missing or invalid saved target".into());
                }
                let profiles = device["profiles"]
                    .as_array()
                    .filter(|p| p.len() == PROFILE_COUNT)
                    .ok_or("Incomplete profile table")?;
                for profile in profiles {
                    if !valid_index(&profile["selected_layer"], super::LAYER_COUNT)
                        || profile.get("layout").is_none()
                    {
                        return Err("Missing or invalid saved layer or layout".into());
                    }
                    let layers = profile["layers"]
                        .as_array()
                        .filter(|l| l.len() == super::LAYER_COUNT)
                        .ok_or("Incomplete layer table")?;
                    for layer in layers {
                        if !matches!(layer["input_latency_ms"].as_u64(), Some(0 | 2 | 8 | 16))
                            || [
                                "target_mode",
                                "actuation_mm",
                                "deadzone_mm",
                                "rapid_trigger",
                                "per_key",
                            ]
                            .iter()
                            .any(|field| layer.get(*field).is_none())
                        {
                            return Err("Incomplete or invalid saved layer settings".into());
                        }
                    }
                    if !matches!(
                        profile["polling_rate_hz"].as_u64(),
                        Some(2000 | 4000 | 8000)
                    ) {
                        return Err("Missing or unsafe saved polling rate".into());
                    }
                }
            }
        }
        crate::presets::migrate_config(&mut value)?;
        let mut config = if value.get("devices").is_some() {
            (if version < 4 {
                serde_json::from_value::<Self>(value)
            } else {
                serde_json::from_str::<Self>(&serialized)
            })
            .map_err(|error| format!("Invalid profile config {}: {error}", path.display()))?
        } else {
            let legacy = serde_json::from_value::<LegacyAppConfig>(value)
                .map_err(|error| format!("Invalid legacy config {}: {error}", path.display()))?;
            let mut profiles = legacy.profiles;
            if profiles.is_empty() {
                profiles = (0..PROFILE_COUNT)
                    .map(|index| ProfileSettings::new(index, KeyboardLayout::Iso))
                    .collect();
            }
            let mut devices = BTreeMap::new();
            devices.insert(
                LEGACY_DEVICE_ID.to_owned(),
                DeviceSettings {
                    selected_profile: legacy.selected_profile,
                    selected_layer: legacy.selected_layer,
                    profiles,
                },
            );
            Self {
                version: CONFIG_VERSION,
                devices,
                ..Self::default()
            }
        };
        config.normalize();
        config.validate_presets()?;
        Ok(Some((config, serialized, version)))
    }

    /// Copy the validated source under the same advisory lock as replacement.
    /// No implicit creation of defaults, migration or hardware access.
    pub fn backup(path: &Path, destination: &Path) -> Result<(), String> {
        if !path.is_file() {
            return Err("No saved configuration to back up".into());
        }
        let (_lock, _) = Self::lock_file(path)?;
        let (_, original, _) = Self::read_document(path)?.ok_or("Configuration disappeared")?;
        write_backup(destination, original.as_bytes(), false)
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        self.save_with_expected(path, None)
    }

    /// Optimistic edit protection, checked under the same lock as replacement.
    pub fn save_if_unchanged(&self, path: &Path, expected: &Self) -> Result<(), String> {
        self.save_with_expected(path, Some(expected))
    }

    fn lock_file(path: &Path) -> Result<(crate::ProcessLock, &Path), String> {
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        fs::create_dir_all(parent).map_err(|error| {
            format!(
                "Unable to create profile config directory {}: {error}",
                parent.display()
            )
        })?;
        let canonical = fs::canonicalize(parent)
            .map_err(|e| e.to_string())?
            .join(path.file_name().ok_or("Config path has no filename")?);
        let mut lock_name = canonical.as_os_str().to_os_string();
        lock_name.push(".lock");
        let lock = glospace_protocol::ProcessLock::acquire_file(Path::new(&lock_name))
            .map_err(|e| e.to_string())?;
        if path.is_symlink() {
            return Err("Use the real profile file path, not a symbolic link".into());
        }
        Ok((lock, parent))
    }

    /// Acquire before a planned manual job, in config → device lock order.
    /// Drop before the post-send optimistic save, which compares again.
    pub fn lock_revision(&self, path: &Path) -> Result<crate::ProcessLock, String> {
        let (lock, _) = Self::lock_file(path)?;
        if Self::load(path)? != *self {
            return Err("Saved configuration changed. Reload before applying.".into());
        }
        Ok(lock)
    }

    fn save_with_expected(&self, path: &Path, expected: Option<&Self>) -> Result<(), String> {
        if self.version != CONFIG_VERSION {
            return Err("Refusing to write an incompatible configuration version".into());
        }
        self.validate_presets()?;
        let serialized = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        if serialized.len() as u64 > MAX_CONFIG_BYTES {
            return Err("Profile config exceeds the 4 MiB safety limit; export/archive unused presets first".into());
        }
        let (_lock, parent) = Self::lock_file(path)?;
        // Even unconditional saves cannot downgrade an unreadable/newer file.
        let source = Self::read_document(path)?;
        if let Some(expected) = expected {
            let changed = match &source {
                Some((cfg, _, _)) => cfg != expected,
                None => expected != &Self::default(),
            };
            if changed {
                return Err("Profiles changed outside this window; restart/reload before saving to avoid overwriting them".into());
            }
        }
        let mut temporary = tempfile::NamedTempFile::new_in(parent).map_err(|e| e.to_string())?;
        use std::io::Write;
        temporary
            .write_all(&serialized)
            .map_err(|e| e.to_string())?;
        temporary.as_file().sync_all().map_err(|e| e.to_string())?;
        // Non-finite floats can serialize as null. Require the exact proposed
        // settings to survive the same reader and migrations before rename.
        if Self::load(temporary.path())? != *self {
            return Err("Refusing to save settings that change when read back".into());
        }
        if let Some((_, original, version)) = source {
            if version < u64::from(CONFIG_VERSION) {
                let mut backup = path.as_os_str().to_os_string();
                backup.push(format!(".pre-v{CONFIG_VERSION}"));
                write_backup(Path::new(&backup), original.as_bytes(), true)?;
            }
        }
        temporary
            .persist(path)
            .map_err(|e| format!("Unable to replace {}: {e}", path.display()))?;
        #[cfg(unix)]
        fs::File::open(parent)
            .and_then(|directory| directory.sync_all())
            .map_err(|e| e.to_string())?;
        Ok(())
    }
}

fn write_backup(path: &Path, original: &[u8], allow_identical: bool) -> Result<(), String> {
    use std::io::Write;
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let write = || -> std::io::Result<()> {
        let mut file = tempfile::NamedTempFile::new_in(parent)?;
        file.write_all(original)?;
        file.as_file().sync_all()?;
        match file.persist_noclobber(path) {
            Ok(_) => {}
            Err(e) if allow_identical && e.error.kind() == ErrorKind::AlreadyExists => {
                // A crash between publishing the backup and replacing the source.
                let metadata = fs::symlink_metadata(path)?;
                if !metadata.is_file()
                    || metadata.len() != original.len() as u64
                    || fs::read(path)? != original
                {
                    return Err(e.error);
                }
                fs::File::open(path)?.sync_all()?;
            }
            Err(e) => return Err(e.error),
        }
        fs::File::open(parent)?.sync_all()
    };
    write().map_err(|e|format!("Cannot safely preserve configuration at {} ({e}). Check the destination and retain existing copies.",path.display()))
}

pub fn default_config_path() -> PathBuf {
    if let Some(directory) = std::env::var_os("XDG_CONFIG_HOME").filter(|value| !value.is_empty()) {
        return PathBuf::from(directory)
            .join("glospace")
            .join("profiles.json");
    }
    if let Some(directory) = std::env::var_os("HOME").filter(|value| !value.is_empty()) {
        return PathBuf::from(directory)
            .join(".config")
            .join("glospace")
            .join("profiles.json");
    }
    PathBuf::from("glospace-profiles.json")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preferences_and_layer_names_round_trip_without_changing_existing_settings() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("profiles.json");
        let mut original = AppConfig::default();
        original
            .ensure_device("fixture", KeyboardLayout::Iso)
            .layer_mut()
            .actuation_mm = 2.3;
        let mut old = serde_json::to_value(&original).unwrap();
        old.as_object_mut().unwrap().remove("preferences");
        fs::write(&path, serde_json::to_vec(&old).unwrap()).unwrap();
        let mut config = AppConfig::load(&path).unwrap();
        assert_eq!(config, original);
        config.preferences = Preferences {
            theme: Theme::Light,
            scale_percent: 125,
            compact: true,
            preview_rate: PreviewRate::Fps60,
            core_brightness: true,
        };
        config.device_mut("fixture").unwrap().layer_mut().name = "Writing".into();
        config.save_if_unchanged(&path, &original).unwrap();
        let mut reloaded = AppConfig::load(&path).unwrap();
        assert_eq!(reloaded, config);
        reloaded
            .device_mut("fixture")
            .unwrap()
            .layer_mut()
            .name
            .clear();
        assert_eq!(reloaded.devices, original.devices);
        assert_eq!(reloaded.presets, original.presets);
        reloaded.preferences.scale_percent = 0;
        reloaded.normalize();
        assert_eq!(reloaded.preferences.scale_percent, 100);
    }

    #[test]
    fn future_and_unrelated_config_files_are_not_silently_normalized() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("profiles.json");
        for invalid in [
            r#"{"version":999,"devices":{}}"#,
            r#"{"unrelated":true}"#,
            "null",
            "[]",
        ] {
            fs::write(&path, invalid).unwrap();
            assert!(AppConfig::load(&path).is_err());
            assert!(AppConfig::default().save(&path).is_err());
            assert_eq!(fs::read_to_string(&path).unwrap(), invalid);
        }
    }

    #[test]
    fn v4_is_read_only_until_a_save_then_layer_overrides_are_version_protected() {
        use crate::presets::{Preset, PresetKind, PresetLighting};
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("profiles.json");
        let mut old = AppConfig {
            version: 4,
            ..Default::default()
        };
        old.ensure_device("board", KeyboardLayout::Iso)
            .profile_mut()
            .lighting_effect = Some(PresetLighting::Rainbow {
            brightness: 100,
            speed: 45,
        });
        let bytes = serde_json::to_vec(&old).unwrap();
        fs::write(&path, &bytes).unwrap();
        let baseline = AppConfig::load(&path).unwrap();
        assert_eq!(fs::read(&path).unwrap(), bytes);
        let mut config = baseline.clone();
        let board = config.device_mut("board").unwrap();
        let mut lights = Preset::profile_draft("Test", PresetKind::Lighting, board).unwrap();
        lights.lighting = Some(PresetLighting::Off {});
        lights.record_applied(board, 0, 1).unwrap();
        config.save_if_unchanged(&path, &baseline).unwrap();
        assert_eq!(
            fs::read(
                directory
                    .path()
                    .join(format!("profiles.json.pre-v{CONFIG_VERSION}"))
            )
            .unwrap(),
            bytes
        );
        let disk = fs::read(&path).unwrap();
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&disk).unwrap()["version"],
            CONFIG_VERSION
        );
        assert!(old.save(&path).is_err());
        assert_eq!(fs::read(&path).unwrap(), disk);
        let loaded = AppConfig::load(&path).unwrap();
        let profile = loaded.device("board").unwrap().profile();
        for l in 0..3 {
            let actual = Preset::workspace_draft(PresetKind::Lighting, profile, l).unwrap();
            assert_eq!(
                actual.lighting,
                if l == 1 {
                    lights.lighting.clone()
                } else {
                    profile.lighting_effect.clone()
                }
            );
        }
        assert!(crate::backend::lighting_state_operations(profile).is_err());
    }

    #[test]
    fn migration_requires_an_exact_durable_original_and_never_replaces_a_conflict() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("profiles.json");
        let backup = dir
            .path()
            .join(format!("profiles.json.pre-v{CONFIG_VERSION}"));
        let original = br#"{ "version":1,"profiles":[{"name":"old"}] }"#;
        fs::write(&path, original).unwrap();
        let baseline = AppConfig::load(&path).unwrap();
        assert!(!backup.exists());
        fs::write(&backup, b"unrelated").unwrap();
        assert!(baseline.save_if_unchanged(&path, &baseline).is_err());
        assert_eq!(fs::read(&path).unwrap(), original);
        assert_eq!(fs::read(&backup).unwrap(), b"unrelated");
        fs::remove_file(&backup).unwrap();
        // Simulate exit just after durable publication of the backup.
        write_backup(&backup, original, true).unwrap();
        baseline.save_if_unchanged(&path, &baseline).unwrap();
        assert_eq!(fs::read(&backup).unwrap(), original);
        assert_eq!(AppConfig::load(&path).unwrap(), baseline);
        assert_eq!(AppConfig::load(&backup).unwrap(), baseline);
    }

    #[test]
    fn backup_uses_source_revision_lock_and_refuses_unreadable_input() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("profiles.json");
        let output = dir.path().join("export.json");
        let cfg = AppConfig::default();
        cfg.save(&path).unwrap();
        let lock = cfg.lock_revision(&path).unwrap();
        assert!(AppConfig::backup(&path, &output).is_err());
        drop(lock);
        fs::write(&path, b"{").unwrap();
        assert!(AppConfig::backup(&path, &output).is_err());
        assert!(!output.exists());
    }

    #[test]
    fn ambiguous_versions_and_lossy_candidates_never_replace_a_profile() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("profiles.json");
        for bad in [
            r#"{"profiles":[],"version":"8"}"#,
            r#"{"version":7,"profiles":[],"presets":{},"preset_assignments":{},"lighting_preset_assignments":{}}"#,
            r#"{"profiles":[],"devices":{}}"#,
        ] {
            fs::write(&path, bad).unwrap();
            assert!(AppConfig::default().save(&path).is_err());
            assert_eq!(fs::read_to_string(&path).unwrap(), bad);
        }
        let path = dir.path().join("good.json");
        let baseline = AppConfig::default();
        baseline.save(&path).unwrap();
        let mut next = baseline.clone();
        let lock = baseline.lock_revision(&path).unwrap();
        assert!(next.save_if_unchanged(&path, &baseline).is_err());
        drop(lock);
        next.ensure_device("board", KeyboardLayout::Iso)
            .layer_mut()
            .actuation_mm = f32::NAN;
        assert!(next.save_if_unchanged(&path, &baseline).is_err());
        assert_eq!(AppConfig::load(&path).unwrap(), baseline);
        next.device_mut("board").unwrap().layer_mut().actuation_mm = 1.0;
        next.save_if_unchanged(&path, &baseline).unwrap();
        assert!(baseline.lock_revision(&path).is_err());
    }

    #[test]
    fn current_context_damage_cannot_synthesize_default_settings() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("profiles.json");
        let mut cfg = AppConfig::default();
        cfg.ensure_device("board", KeyboardLayout::Iso);
        for case in 0..10 {
            let mut raw = serde_json::to_value(&cfg).unwrap();
            let device = &mut raw["devices"]["board"];
            match case {
                0 => device["profiles"] = serde_json::json!([]),
                1 => device["profiles"][0]["layers"] = serde_json::json!([]),
                2 => device["profiles"][0]["polling_rate_hz"] = 1000.into(),
                3 => device["selected_profile"] = 255.into(),
                4 => device["selected_layer"] = 3.into(),
                5 => device["profiles"][1]["selected_layer"] = 4.into(),
                6 => {
                    device.as_object_mut().unwrap().remove("selected_profile");
                }
                7 => {
                    device["profiles"][0]
                        .as_object_mut()
                        .unwrap()
                        .remove("layout");
                }
                8 => device["profiles"][0]["layers"][0] = serde_json::json!({}),
                _ => {
                    raw.as_object_mut().unwrap().remove("version");
                }
            }
            let bytes = serde_json::to_vec(&raw).unwrap();
            fs::write(&path, &bytes).unwrap();
            assert!(AppConfig::load(&path).is_err());
            assert!(cfg.lock_revision(&path).is_err());
            assert!(cfg.save(&path).is_err());
            assert_eq!(fs::read(&path).unwrap(), bytes);
        }
    }

    #[test]
    fn stale_editor_cannot_overwrite_external_edits() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("profiles.json");
        let original = AppConfig::default();
        original.save(&path).unwrap();
        let mut external = original.clone();
        external.ensure_device("external", KeyboardLayout::Iso);
        external.save(&path).unwrap();
        assert!(original.save_if_unchanged(&path, &original).is_err());
        assert_eq!(AppConfig::load(&path).unwrap(), external);
    }

    #[test]
    fn exclusive_lock_is_released_on_drop_and_keeps_its_inode() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("test.lock");
        let first = glospace_protocol::ProcessLock::acquire_file(&path).unwrap();
        assert!(matches!(
            glospace_protocol::ProcessLock::acquire_file(&path),
            Err(glospace_protocol::GmmkError::DeviceBusy)
        ));
        drop(first);
        assert!(path.is_file());
        assert!(glospace_protocol::ProcessLock::acquire_file(&path).is_ok());
    }

    #[test]
    fn concurrent_checked_saves_have_exactly_one_winner() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("profiles.json");
        let initial = AppConfig::default();
        initial.save(&path).unwrap();
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(2));
        let workers: Vec<_> = (0..2)
            .map(|index| {
                let barrier = barrier.clone();
                let path = path.clone();
                let initial = initial.clone();
                std::thread::spawn(move || {
                    let mut config = initial.clone();
                    config.ensure_device(&format!("writer-{index}"), KeyboardLayout::Iso);
                    barrier.wait();
                    config.save_if_unchanged(&path, &initial).is_ok()
                })
            })
            .collect();
        assert_eq!(
            workers
                .into_iter()
                .filter_map(|worker| worker.join().ok())
                .filter(|success| *success)
                .count(),
            1
        );
        assert_eq!(AppConfig::load(&path).unwrap().devices.len(), 1);
    }

    #[test]
    fn device_profiles_round_trip_every_setting() {
        let mut config = AppConfig::default();
        let device = config.ensure_device("342d:e3f0:test", KeyboardLayout::Ansi);
        device.selected_profile = 2;
        device.selected_layer = 1;
        device.profile_mut().selected_layer = 1;
        device.profile_mut().polling_rate_hz = 4_000;
        device.layer_mut().target_mode = KeyTargetMode::PerKey;
        device.layer_mut().per_key.insert(
            "KeyA".to_owned(),
            KeyPerformanceSettings {
                actuation_mm: 0.5,
                ..KeyPerformanceSettings::default()
            },
        );
        device.profile_mut().lighting.per_key.insert(
            "KeyA".to_owned(),
            LightingChoice {
                color: [1, 2, 3],
                brightness: 42,
            },
        );

        let serialized = serde_json::to_string(&config).unwrap();
        let decoded: AppConfig = serde_json::from_str(&serialized).unwrap();
        assert_eq!(decoded, config);
    }

    #[test]
    fn version_one_config_migrates_to_device_scoped_storage() {
        let legacy = r#"{
            "version": 1,
            "selected_profile": 1,
            "selected_layer": 2,
            "profiles": [{"name":"Legacy","polling_rate_hz":4000}]
        }"#;
        let directory =
            std::env::temp_dir().join(format!("glospace-migration-test-{}", std::process::id()));
        let path = directory.join("profiles.json");
        std::fs::create_dir_all(&directory).unwrap();
        std::fs::write(&path, legacy).unwrap();
        let mut config = AppConfig::load(&path).unwrap();

        let migrated = config.ensure_device("342d:e3f0:connected", KeyboardLayout::Iso);
        assert_eq!(migrated.selected_profile, 1);
        assert_eq!(migrated.selected_layer, 2);
        assert_eq!(migrated.profiles[0].name, "Legacy");
        assert_eq!(migrated.profiles[0].polling_rate_hz, 4_000);

        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(directory).unwrap();
    }

    #[test]
    fn profile_file_is_saved_and_loaded() {
        let directory =
            std::env::temp_dir().join(format!("glospace-profile-test-{}", std::process::id()));
        let path = directory.join("profiles.json");
        let mut config = AppConfig::default();
        config.ensure_device("device-a", KeyboardLayout::Iso);

        config.save(&path).unwrap();
        let loaded = AppConfig::load(&path).unwrap();
        assert_eq!(loaded, config);

        std::fs::remove_file(path).unwrap();
        std::fs::remove_file(directory.join("profiles.json.lock")).unwrap();
        std::fs::remove_dir(directory).unwrap();
    }
}
