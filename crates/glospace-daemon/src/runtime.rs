// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
use crate::{policy::Policy, Args};
use glospace_core::{
    model::{default_config_path, AppConfig},
    monitor::{unix_seconds, MonitorStatus, ObservedDevice},
    planner::Pair,
};
use glospace_protocol::{GmmkDevice, GmmkError, ProcessLock, ProfileEvents, SupportedDevice};
use hidapi::HidApi;
use std::{
    collections::BTreeMap,
    path::Path,
    time::{Duration, Instant, SystemTime},
};

type Stamp = (u64, Option<SystemTime>, u64);
fn stamp(path: &Path) -> Option<Stamp> {
    let metadata = std::fs::metadata(path).ok()?;
    #[cfg(unix)]
    let inode = {
        use std::os::unix::fs::MetadataExt;
        metadata.ino()
    };
    #[cfg(not(unix))]
    let inode = 0;
    Some((metadata.len(), metadata.modified().ok(), inode))
}

struct Entry {
    device: SupportedDevice,
    events: Option<ProfileEvents>,
    events_confirmed: bool,
    policy: Policy<Pair>,
    last_query: Option<Instant>,
    pair: Option<(u8, u8)>,
    state: String,
}

impl Entry {
    fn discard_failed_events(&mut self) {
        self.events = None;
        self.events_confirmed = false;
        // A quick reconnect can reuse the same hidraw path between discovery
        // passes. Never treat its first state as a write-worthy transition.
        self.policy = Policy::new(false);
        self.pair = None;
        self.last_query = None;
    }
}

/// Reconcile discovery separately from I/O so disconnect/path reuse can be tested
/// without unplugging hardware. Failed passive handles are retried only at the
/// existing five-second discovery cadence, never in a busy loop.
fn reconcile_devices(
    entries: &mut BTreeMap<String, Entry>,
    devices: Vec<SupportedDevice>,
    mut open_events: impl FnMut(&str) -> Option<ProfileEvents>,
) {
    // A duplicated ID or aliased endpoint cannot confirm a physical target.
    let devices: Vec<_> = devices
        .iter()
        .filter(|d| {
            devices
                .iter()
                .filter(|other| other.instance_id == d.instance_id || other.path == d.path)
                .count()
                == 1
        })
        .cloned()
        .collect();
    entries.retain(|id, entry| {
        let connected = devices
            .iter()
            .any(|d| d.instance_id == *id && d.path == entry.device.path);
        if !connected {
            eprintln!("{id}: disconnected or HID path changed; discarding stale handles");
        }
        connected
    });
    for device in devices {
        let entry = entries
            .entry(device.instance_id.clone())
            .or_insert_with(|| Entry {
                events: None,
                events_confirmed: false,
                device,
                policy: Policy::new(false),
                last_query: None,
                pair: None,
                state: "connected".into(),
            });
        if entry.events.is_none() {
            entry.events = open_events(&entry.device.path);
            entry.events_confirmed = false;
        }
    }
}

fn profile(device: &GmmkDevice) -> Result<(u8, u8), String> {
    let data = device.get_profile().map_err(|e| e.to_string())?;
    if data.len() != 65 {
        return Err("Incomplete profile response".into());
    }
    GmmkDevice::parse_profile_response(&data).map_err(|e| e.to_string())
}

pub fn run(args: Args) -> Result<(), String> {
    args.observation_only()?;
    let _singleton = ProcessLock::acquire("profile-monitor").map_err(|e| e.to_string())?;
    let path = args.config.clone().unwrap_or_else(default_config_path);
    let mut api = HidApi::new().map_err(|e| e.to_string())?;
    let start = Instant::now();
    let mut entries: BTreeMap<String, Entry> = BTreeMap::new();
    let mut discovered = None::<Instant>;
    let mut loaded = false;
    let mut loaded_stamp = None;
    let mut config = AppConfig::default();
    let mut config_error = None::<String>;
    let mut last_wall = SystemTime::now();
    let mut previous_foreground = false;
    let mut last_status = Vec::new();
    let mut published = Instant::now();
    let mut first_status = true;
    let mut idle = 0u32;
    eprintln!(
        "GloSpace monitor · observation only · config {}",
        path.display()
    );

    loop {
        if args
            .run_for
            .is_some_and(|seconds| start.elapsed() >= Duration::from_secs(seconds))
        {
            break;
        }
        let now = Instant::now();
        let wall = SystemTime::now();
        let resumed = wall.duration_since(last_wall).unwrap_or_default() > Duration::from_secs(20);
        last_wall = wall;
        if resumed {
            entries.clear();
            discovered = None;
            eprintln!("Long scheduling/suspend gap: reconnecting and taking a fresh baseline");
        }

        let current_stamp = stamp(&path);
        let config_changed = !loaded || current_stamp != loaded_stamp;
        if config_changed {
            loaded = true;
            loaded_stamp = current_stamp;
            match AppConfig::load(&path) {
                Ok(new_config) => {
                    config = new_config;
                    if config_error.take().is_some() {
                        for entry in entries.values_mut().filter(|e| e.pair.is_some()) {
                            entry.state = "observing".into();
                        }
                    }
                }
                Err(error) => {
                    eprintln!("Saved settings unavailable: {error}");
                    config_error = Some(error);
                    for entry in entries.values_mut() {
                        entry.policy = Policy::new(false);
                        entry.state = "invalid config".into();
                    }
                }
            }
        }

        let foreground = match ProcessLock::acquire("foreground-ui") {
            Ok(_probe) => false,
            Err(GmmkError::DeviceBusy) => true,
            Err(error) => return Err(error.to_string()),
        };
        if foreground != previous_foreground {
            for entry in entries.values_mut() {
                entry.policy = Policy::new(false);
                entry.last_query = None;
            }
            previous_foreground = foreground;
        }

        if discovered.is_none_or(|last| last.elapsed() >= Duration::from_secs(5)) {
            api.refresh_devices().map_err(|e| e.to_string())?;
            let devices = GmmkDevice::supported_devices(&api);
            reconcile_devices(&mut entries, devices, |path| {
                ProfileEvents::open(&api, path).ok()
            });
            discovered = Some(now);
        }

        let mut pending = false;
        for entry in entries.values_mut() {
            let event = match entry.events.as_mut().map(ProfileEvents::latest) {
                Some(Ok(event)) => event,
                Some(Err(error)) => {
                    eprintln!(
                        "{}: input notifications unavailable ({error}); using query fallback",
                        entry.device.instance_id
                    );
                    entry.discard_failed_events();
                    None
                }
                None => None,
            };
            // Event-capable endpoint: query as a periodic safety net; otherwise adaptive polling.
            let interval = if entry.events_confirmed {
                30
            } else if idle < 10 {
                1
            } else {
                5
            };
            let due = entry
                .last_query
                .is_none_or(|last| last.elapsed() >= Duration::from_secs(interval));
            let changed_event =
                event.is_some_and(|hint| !entry.events_confirmed || entry.pair != Some(hint));
            if !due && !changed_event && !entry.policy.needs_confirmation() {
                continue;
            }
            entry.last_query = Some(now);
            let device = match GmmkDevice::try_open_path(&api, &entry.device.path) {
                Ok(device) => device,
                Err(error) => {
                    entry.policy = Policy::new(false);
                    entry.pair = None;
                    entry.state = error.to_string();
                    continue;
                }
            };
            let pair = match profile(&device) {
                Ok(pair) => pair,
                Err(error) => {
                    entry.policy = Policy::new(false);
                    entry.pair = None;
                    entry.state = error;
                    continue;
                }
            };
            drop(device);
            if event == Some(pair) {
                entry.events_confirmed = true;
            }
            let changed = entry.pair != Some(pair);
            entry.pair = Some(pair);
            if changed {
                idle = 0;
            }
            if changed || config_changed {
                entry.state = "observing".into();
            }
            if config_error.is_some() {
                entry.state = "invalid config".into();
                continue;
            }
            // Observation needs only the pair. Do not construct lighting
            // reports, read the device on configuration edits or replay on resume.
            entry.policy.observe(pair);
            pending |= entry.policy.needs_confirmation();
        }

        let status: Vec<_> = entries
            .values()
            .map(|entry| ObservedDevice {
                id: entry.device.instance_id.clone(),
                path: entry.device.path.clone(),
                hardware_layout: entry.device.layout.clone(),
                notifications_confirmed: entry.events_confirmed,
                assigned_lighting_preset_id: if config_error.is_none() {
                    entry.pair.and_then(|(profile, layer)| {
                        config
                            .assigned_preset_kind(
                                glospace_core::presets::PresetKind::Lighting,
                                &entry.device.instance_id,
                                profile,
                                layer,
                            )
                            .map(|(id, _)| id.to_owned())
                    })
                } else {
                    None
                },
                assigned_preset_id: if config_error.is_none() {
                    entry.pair.and_then(|(profile, layer)| {
                        config
                            .assigned_preset(&entry.device.instance_id, profile, layer)
                            .map(|(id, _)| id.to_owned())
                    })
                } else {
                    None
                },
                configured_layout: entry.pair.and_then(|(profile, _)| {
                    config
                        .device(&entry.device.instance_id)?
                        .profiles
                        .get(usize::from(profile))
                        .map(|saved| saved.layout.label().to_owned())
                }),
                profile: entry.pair.map(|p| p.0),
                layer: entry.pair.map(|p| p.1),
                state: if foreground {
                    format!("{} (GUI active; observing only)", entry.state)
                } else {
                    entry.state.clone()
                },
            })
            .collect();
        if status != last_status
            || published.elapsed() >= Duration::from_secs(20)
            || args.once
            || first_status
        {
            if status != last_status {
                for device in &status {
                    eprintln!(
                        "{} {:?}/{:?}: {}",
                        device.id, device.profile, device.layer, device.state
                    );
                }
            }
            MonitorStatus {
                observed_at: unix_seconds(),
                devices: status.clone(),
            }
            .write()?;
            last_status = status;
            published = Instant::now();
            first_status = false;
        }
        if args.once {
            break;
        }
        idle = idle.saturating_add(1);
        let delay = Duration::from_secs(if pending || idle < 10 { 1 } else { 5 });
        let delay = args.run_for.map_or(delay, |seconds| {
            delay.min(Duration::from_secs(seconds).saturating_sub(start.elapsed()))
        });
        let waiting = Instant::now();
        let mut notified = false;
        // The primary input endpoint wakes the loop immediately. Additional devices
        // are drained on each pass and retain the bounded polling safety net.
        if let Some(entry) = entries.values_mut().find(|entry| entry.events.is_some()) {
            let previous = if entry.events_confirmed {
                entry.pair
            } else {
                None
            };
            if let Some(events) = &mut entry.events {
                match events.wait_for_change(delay, previous) {
                    Ok(changed) => notified = changed,
                    Err(error) => {
                        eprintln!(
                            "{}: input notifications unavailable ({error}); using query fallback",
                            entry.device.instance_id
                        );
                        entry.discard_failed_events();
                    }
                }
            }
        }
        if !notified {
            std::thread::sleep(delay.saturating_sub(waiting.elapsed()));
        }
    }
    // Explicitly expire observations on normal exit; crashes expire via the timestamp.
    if !args.once {
        MonitorStatus {
            observed_at: 0,
            devices: vec![],
        }
        .write()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn test_device(path: &str) -> SupportedDevice {
        SupportedDevice {
            instance_id: "test-device".into(),
            path: path.into(),
            name: "Test".into(),
            device_type: "keyboard".into(),
            layout: "ISO".into(),
            vendor_id: 0,
            product_id: 0,
        }
    }

    #[test]
    fn ambiguous_endpoint_drops_prior_observations() {
        let mut entries = BTreeMap::new();
        reconcile_devices(&mut entries, vec![test_device("/test/1")], |_| None);
        entries.get_mut("test-device").unwrap().pair = Some((1, 1));
        for same_id in [true, false] {
            let mut other = test_device(if same_id { "/test/2" } else { "/test/1" });
            if !same_id {
                other.instance_id = "alias".into();
            }
            reconcile_devices(&mut entries, vec![test_device("/test/1"), other], |_| {
                panic!("ambiguous open")
            });
            assert!(entries.is_empty());
        }
    }

    #[test]
    fn discovery_retries_missing_events_without_resetting_same_device() {
        let mut entries = BTreeMap::new();
        let mut attempts = 0;
        for _ in 0..3 {
            reconcile_devices(&mut entries, vec![test_device("/test/1")], |_| {
                attempts += 1;
                None
            });
            let entry = entries.get_mut("test-device").unwrap();
            assert!(!entry.events_confirmed);
            entry.pair = Some((0, 0));
        }
        assert_eq!(attempts, 3);
        assert_eq!(entries["test-device"].pair, Some((0, 0)));
    }

    #[test]
    fn failed_input_rebaselines_even_when_reconnect_reuses_the_same_path() {
        let mut entries = BTreeMap::new();
        reconcile_devices(&mut entries, vec![test_device("/test/1")], |_| None);
        let entry = entries.get_mut("test-device").unwrap();
        let original = (0, 0);
        entry.policy.observe(original);
        entry.policy.observe(original);
        entry.pair = Some((0, 0));
        entry.last_query = Some(Instant::now());
        entry.events_confirmed = true;
        entry.discard_failed_events();
        assert_eq!(entry.pair, None);
        assert!(entry.last_query.is_none());
        assert!(!entry.events_confirmed);
        let reconnected = (1, 0);
        assert!(!entry.policy.observe(reconnected));
        assert!(!entry.policy.observe(reconnected));
    }

    #[test]
    fn disconnect_and_changed_path_discard_state_and_take_no_write_baseline() {
        let mut entries = BTreeMap::new();
        reconcile_devices(&mut entries, vec![test_device("/test/1")], |_| None);
        entries.get_mut("test-device").unwrap().pair = Some((2, 2));
        reconcile_devices(&mut entries, vec![test_device("/test/2")], |_| None);
        assert_eq!(entries["test-device"].pair, None);
        assert_eq!(entries["test-device"].device.path, "/test/2");
        reconcile_devices(&mut entries, vec![], |_| None);
        assert!(entries.is_empty());
        reconcile_devices(&mut entries, vec![test_device("/test/2")], |_| None);
        let entry = entries.get_mut("test-device").unwrap();
        let selection = (2, 2);
        assert!(!entry.policy.observe(selection));
        assert!(!entry.policy.observe(selection));
        assert!(!entry.policy.needs_confirmation());
    }

    #[test]
    fn profile_file_creation_replacement_and_removal_are_detected() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("profiles.json");
        assert_eq!(stamp(&path), None);
        std::fs::write(&path, b"first").unwrap();
        let initial = stamp(&path);
        let mut replacement = tempfile::NamedTempFile::new_in(directory.path()).unwrap();
        replacement
            .write_all(b"second profile configuration")
            .unwrap();
        replacement.persist(&path).unwrap();
        assert_ne!(stamp(&path), initial);
        std::fs::remove_file(path).unwrap();
        assert_eq!(stamp(&directory.path().join("profiles.json")), None);
    }
}
