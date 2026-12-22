// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
//! No HID access, real configuration files, daemon control or worker threads.
use super::*;
use crate::app::{JobEffect, JobFinished, JobValue};
use crate::backend::{DeviceDescriptor, DeviceSnapshot};
use crate::model::{AppConfig, KeyboardLayout};
use eframe::egui;
use glospace_core::monitor::ObservedDevice;

const ID: &str = "test-keyboard";

fn app() -> GloSpaceApp {
    let mut config = AppConfig::default();
    let settings = config.ensure_device(ID, KeyboardLayout::Iso);
    settings.profiles[1].layout = KeyboardLayout::Ansi;
    settings.profiles[1].lighting.palette.color = [12, 34, 56];
    settings.profiles[1].layers[2].actuation_mm = 2.3;
    GloSpaceApp::from_config(config, "/not-a-profile-file".into(), "Ready".into(), true)
}

fn descriptor(id: &str) -> DeviceDescriptor {
    DeviceDescriptor {
        id: id.into(),
        path: "/not-a-device".into(),
        name: "Test keyboard".into(),
        device_type: "keyboard".into(),
        layout: "ISO".into(),
        vendor_id: 0x342d,
        product_id: 0xe3f0,
    }
}

fn observe(app: &mut GloSpaceApp, id: &str, pair: Option<(u8, u8)>) {
    app.accept_monitor_status(Some(MonitorStatus {
        observed_at: glospace_core::monitor::unix_seconds(),
        devices: vec![ObservedDevice {
            id: id.into(),
            path: "/not-a-device".into(),
            hardware_layout: "ISO".into(),
            configured_layout: Some("ISO".into()),
            notifications_confirmed: false,
            assigned_preset_id: None,
            assigned_lighting_preset_id: None,
            profile: pair.map(|p| p.0),
            layer: pair.map(|p| p.1),
            state: "observing".into(),
        }],
    }));
}

fn finish(app: &mut GloSpaceApp, effect: JobEffect, value: JobValue) {
    let (sender, receiver) = std::sync::mpsc::channel();
    sender
        .send(JobFinished {
            effect,
            result: Ok(value),
        })
        .unwrap();
    app.receiver = Some(receiver);
    app.poll_job(&egui::Context::default());
}

fn editing(app: &GloSpaceApp, id: &str) -> (usize, usize) {
    let settings = app.config.device(id).unwrap();
    (settings.selected_profile, settings.selected_layer)
}

fn manual(app: &mut GloSpaceApp, pair: (usize, usize)) {
    // Same staged fields and generation changed by the Overview controls.
    app.editing_generation = app.editing_generation.wrapping_add(1);
    app.select_editing_pair(ID, pair);
}

#[test]
fn startup_waits_for_selection_then_reuses_daemon_state_without_jobs() {
    let mut app = app();
    observe(&mut app, ID, Some((1, 2)));
    finish(
        &mut app,
        JobEffect::Discover,
        JobValue::Devices(vec![descriptor(ID)]),
    );
    assert!(app.selected_device_id.is_none());
    assert_eq!(editing(&app, ID), (0, 0));
    app.select_device(&egui::Context::default(), ID);
    assert_eq!(app.selected_device_id.as_deref(), Some(ID));
    assert_eq!(editing(&app, ID), (1, 2));
    assert_eq!(
        app.config
            .device(ID)
            .unwrap()
            .profile()
            .lighting
            .palette
            .hex(),
        "#0C2238"
    );
    assert_eq!(
        app.config.device(ID).unwrap().profile().layout,
        KeyboardLayout::Ansi
    );
    assert_eq!(app.config.device(ID).unwrap().layer().actuation_mm, 2.3);
    assert!(app.receiver.is_none());
    assert!(app.save_after.is_none());
    assert!(app.firmware.is_empty());
}

#[test]
fn manual_selection_survives_heartbeats_but_next_hardware_change_follows() {
    let mut app = app();
    app.selected_device_id = Some(ID.into());
    observe(&mut app, ID, Some((0, 0)));
    manual(&mut app, (2, 1));
    for _ in 0..3 {
        observe(&mut app, ID, Some((0, 0)));
    }
    assert_eq!(editing(&app, ID), (2, 1));
    assert_eq!(app.hardware_profiles[ID], (0, 0));
    observe(&mut app, ID, Some((1, 2)));
    assert_eq!(editing(&app, ID), (1, 2));
    // Confirmed layer state is reflected too; this is not a hardware layer test.
    observe(&mut app, ID, Some((1, 0)));
    assert_eq!(editing(&app, ID), (1, 0));
    assert!(app.receiver.is_none());
    assert!(app.save_after.is_none());
}

#[test]
fn unsaved_layer_settings_survive_switches() {
    let mut app = app();
    app.selected_device_id = Some(ID.into());
    observe(&mut app, ID, Some((0, 0)));
    app.config.device_mut(ID).unwrap().layer_mut().actuation_mm = 1.7;
    app.record_change();
    let deadline = app.save_after;
    let saved = app.saved_config.clone();
    app.confirm_reset = true;
    observe(&mut app, ID, Some((1, 2)));
    assert_eq!(
        app.config
            .device(ID)
            .unwrap()
            .profile()
            .lighting
            .palette
            .hex(),
        "#0C2238"
    );
    assert!(!app.confirm_reset);
    // Render the actual pages with an in-memory egui context: new layout and
    // settings render without a window, workers, firmware reads or writes.
    let context = egui::Context::default();
    let mut output = context.run_ui(Default::default(), |ui| {
        app.performance_ui(ui);
        app.lighting_ui(ui);
        app.overview_ui(ui);
    });
    output.textures_delta.clear(); // No GPU in this headless view regression.
    observe(&mut app, ID, Some((0, 0)));
    assert_eq!(app.config.device(ID).unwrap().layer().actuation_mm, 1.7);
    assert_eq!(app.save_after, deadline);
    assert_eq!(app.saved_config, saved);
    assert!(app.config.device(ID).unwrap().layer().per_key.is_empty());
    assert!(app
        .config
        .device(ID)
        .unwrap()
        .profile()
        .lighting
        .per_key
        .is_empty());
    assert!(app.receiver.is_none());
}

#[test]
fn unknown_busy_stale_missing_and_invalid_state_do_not_undo_manual_selection() {
    let mut app = app();
    app.selected_device_id = Some(ID.into());
    observe(&mut app, ID, Some((0, 0)));
    manual(&mut app, (2, 2));
    observe(&mut app, ID, None);
    assert!(!app.hardware_profiles.contains_key(ID));
    observe(&mut app, ID, Some((0, 0)));
    assert_eq!(editing(&app, ID), (2, 2));
    // MonitorStatus::read maps expired files to None.
    app.accept_monitor_status(None);
    observe(&mut app, ID, Some((0, 0)));
    assert_eq!(app.hardware_profiles[ID], (0, 0));
    assert_eq!(editing(&app, ID), (2, 2));
    app.accept_monitor_status(Some(MonitorStatus {
        observed_at: 0,
        devices: vec![],
    }));
    observe(&mut app, ID, Some((255, 255)));
    assert_eq!(editing(&app, ID), (2, 2));
    observe(&mut app, ID, Some((0, 0)));
    assert_eq!(editing(&app, ID), (2, 2));
    observe(&mut app, ID, Some((1, 0)));
    assert_eq!(editing(&app, ID), (1, 0));
}

#[test]
fn late_fallback_cannot_override_new_daemon_state_or_manual_selection() {
    let mut app = app();
    app.selected_device_id = Some(ID.into());
    let pending = JobEffect::ReadSelection {
        device_id: ID.into(),
        observation_generation: 0,
        editing_generation: 0,
    };
    observe(&mut app, ID, Some((2, 1)));
    finish(&mut app, pending, JobValue::Selection(0, 0));
    assert_eq!(editing(&app, ID), (2, 1));
    assert_eq!(app.hardware_profiles[ID], (2, 1));

    let mut app = super::tests::app();
    app.selected_device_id = Some(ID.into());
    manual(&mut app, (2, 0));
    finish(
        &mut app,
        JobEffect::ReadSelection {
            device_id: ID.into(),
            observation_generation: 0,
            editing_generation: 0,
        },
        JobValue::Selection(0, 0),
    );
    assert_eq!(editing(&app, ID), (2, 0));
    assert_eq!(app.hardware_profiles[ID], (0, 0));
    observe(&mut app, ID, Some((0, 0)));
    assert_eq!(editing(&app, ID), (2, 0));
    observe(&mut app, ID, Some((1, 0)));
    assert_eq!(editing(&app, ID), (1, 0));
}

#[test]
fn startup_fallback_follows_without_losing_edits_made_while_waiting() {
    let mut app = app();
    app.selected_device_id = Some(ID.into());
    app.sync_editors();
    app.config.device_mut(ID).unwrap().layer_mut().actuation_mm = 2.1;
    app.record_change();
    finish(
        &mut app,
        JobEffect::ReadSelection {
            device_id: ID.into(),
            observation_generation: 0,
            editing_generation: 0,
        },
        JobValue::Selection(1, 2),
    );
    assert_eq!(editing(&app, ID), (1, 2));
    manual(&mut app, (0, 0));
    assert_eq!(app.config.device(ID).unwrap().layer().actuation_mm, 2.1);
}

#[test]
fn firmware_and_apply_completions_do_not_replace_confirmed_hardware_state() {
    let mut app = app();
    app.devices.push(descriptor(ID));
    app.selected_device_id = Some(ID.into());
    observe(&mut app, ID, Some((2, 1)));
    manual(&mut app, (1, 0));
    let device = descriptor(ID);
    let snapshot = DeviceSnapshot {
        active_profile: 0,
        active_layer: 0,
        firmware: "test firmware".into(),
        firmware_update: glospace_core::FirmwareUpdateReport {
            status: glospace_core::FirmwareCheckStatus::UpToDate,
            model: device.name,
            product_id: None,
            compatibility: String::new(),
            manifest_url: String::new(),
            components: vec![],
            message: String::new(),
        },
    };
    finish(
        &mut app,
        JobEffect::Refresh {
            device_id: ID.into(),
            connection_generation: 0,
        },
        JobValue::Snapshot(snapshot),
    );
    finish(
        &mut app,
        JobEffect::Tool,
        JobValue::Message("command completed".into()),
    );
    assert_eq!(app.hardware_profiles[ID], (2, 1));
    assert_eq!(editing(&app, ID), (1, 0));
    assert_eq!(app.firmware[ID], "test firmware");
}

#[test]
fn other_device_observations_do_not_replace_visible_drafts() {
    let mut app = app();
    app.config.ensure_device("other", KeyboardLayout::Iso);
    app.selected_device_id = Some(ID.into());
    observe(&mut app, ID, Some((0, 0)));
    observe(&mut app, "other", Some((1, 1)));
    assert_eq!(editing(&app, ID), (0, 0));
    assert_eq!(editing(&app, "other"), (0, 0)); // Unselected device state is cached, not staged.
    app.selected_device_id = Some("other".into());
    app.sync_editors();
    app.selected_device_id = Some(ID.into());
    app.sync_editors();
}

#[test]
fn old_monitor_file_cannot_replace_a_newer_fallback_query() {
    let mut app = app();
    app.selected_device_id = Some(ID.into());
    observe(&mut app, ID, Some((0, 0)));
    let old_status = app.last_monitor_status.clone().unwrap();
    let generation = app.observation_generations[ID];
    app.accept_monitor_status(None);
    finish(
        &mut app,
        JobEffect::ReadSelection {
            device_id: ID.into(),
            observation_generation: generation,
            editing_generation: 0,
        },
        JobValue::Selection(1, 0),
    );
    app.accept_monitor_status(Some(old_status));
    assert_eq!(editing(&app, ID), (1, 0));
    assert_eq!(app.hardware_profiles[ID], (1, 0));
}

#[test]
fn no_selection_hides_device_routes_and_starts_no_jobs() {
    let mut app = GloSpaceApp::from_config(
        AppConfig::default(),
        "/not-a-profile-file".into(),
        "Ready".into(),
        true,
    );
    assert_eq!(crate::app::Page::DEVICE_PAGES.len(), 6);
    let original = app.config.clone();
    let ctx = egui::Context::default();
    let mut out = ctx.run_ui(Default::default(), |ui| {
        app.page = crate::app::Page::Lighting;
        app.workspace(ui);
    });
    let text = out
        .shapes
        .iter()
        .filter_map(|s| {
            if let egui::Shape::Text(t) = &s.shape {
                Some(t.galley.text())
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    assert_eq!(app.page, crate::app::Page::Overview);
    assert!(text.contains(&"Choose a device"));
    assert!(!text.iter().any(|t| matches!(
        *t,
        "Performance" | "Firmware" | "Lighting" | "Settings" | "Apply"
    )));
    out.textures_delta.clear();
    assert!(app.selected_device_id.is_none());
    assert!(app.receiver.is_none());
    assert_eq!(app.config, original);
}

#[test]
fn switching_devices_reuses_confirmed_state_and_preserves_each_draft() {
    let mut app = app();
    app.config.ensure_device("other", KeyboardLayout::Iso);
    let mut other = descriptor("other");
    other.path = "/other".into();
    app.devices = vec![descriptor(ID), other];
    app.observe_hardware(ID, (1, 2), true);
    app.observe_hardware("other", (2, 0), true);
    assert_eq!(editing(&app, ID), (0, 0));
    assert_eq!(editing(&app, "other"), (0, 0));
    let ctx = egui::Context::default();
    app.select_device(&ctx, ID);
    assert_eq!(editing(&app, ID), (1, 2));
    app.config.device_mut(ID).unwrap().layer_mut().actuation_mm = 2.6;
    app.select_device(&ctx, "other");
    assert_eq!(editing(&app, "other"), (2, 0));
    app.select_device(&ctx, ID);
    assert_eq!(app.config.device(ID).unwrap().layer().actuation_mm, 2.6);
    assert!(app.receiver.is_none());
}

#[test]
fn disconnect_clears_connection_state_but_not_drafts_and_reconnect_requires_selection() {
    let mut app = app();
    app.devices = vec![descriptor(ID)];
    app.observe_hardware(ID, (0, 0), true);
    app.select_device(&egui::Context::default(), ID);
    app.config.device_mut(ID).unwrap().layer_mut().actuation_mm = 2.4;
    app.firmware.insert(ID.into(), "Old firmware".into());
    app.accept_monitor_status(Some(MonitorStatus {
        observed_at: glospace_core::monitor::unix_seconds(),
        devices: vec![],
    }));
    assert!(app.selected_device_id.is_none());
    assert!(app.devices.is_empty());
    assert!(app.firmware.is_empty());
    assert_eq!(app.config.device(ID).unwrap().layer().actuation_mm, 2.4);
    let generation = app.observation_generations[ID];
    finish(
        &mut app,
        JobEffect::ReadSelection {
            device_id: ID.into(),
            observation_generation: generation - 1,
            editing_generation: 0,
        },
        JobValue::Selection(2, 2),
    );
    assert!(!app.hardware_profiles.contains_key(ID));
    observe(&mut app, ID, Some((0, 0)));
    assert!(app.inventory_refresh_pending);
    finish(
        &mut app,
        JobEffect::Discover,
        JobValue::Devices(vec![descriptor(ID)]),
    );
    assert!(app.selected_device_id.is_none());
    app.select_device(&egui::Context::default(), ID);
    assert!(app.receiver.is_none());
}

#[test]
fn recorded_success_requires_same_unique_connection() {
    let mut app = app();
    app.devices.push(descriptor(ID));
    app.selected_device_id = Some(ID.into());
    for stale in [false, true] {
        app.pending_target = Some(crate::app::state::PendingTarget {
            solid: None,
            submission: None,
            polling: None,
            id: ID.into(),
            path: "/not-a-device".into(),
            connection: 0,
            receipt: Some("Lighting".into()),
        });
        if stale {
            app.forget_connection(ID);
            app.selected_device_id = Some(ID.into());
        }
        finish(&mut app, JobEffect::Tool, JobValue::Message("done".into()));
        assert_eq!(app.last_apply.contains_key(ID), !stale);
    }
    app.observe_hardware(ID, (0, 0), true);
    app.devices.push(descriptor(ID));
    assert!(app.selected_descriptor().is_none());
}

#[test]
fn returning_to_device_keeps_manual_edit_context_until_a_real_transition() {
    let mut app = app();
    app.config.ensure_device("two", KeyboardLayout::Iso);
    let mut second = descriptor("two");
    second.path = "/other".into();
    app.devices = vec![descriptor(ID), second];
    for id in [ID, "two"] {
        app.observe_hardware(id, (0, 0), true);
    }
    let ctx = egui::Context::default();
    app.select_device(&ctx, ID);
    manual(&mut app, (2, 1));
    app.select_device(&ctx, "two");
    app.observe_hardware(ID, (0, 0), true);
    app.select_device(&ctx, ID);
    assert_eq!(editing(&app, ID), (2, 1));
    assert_eq!(app.hardware_profiles[ID], (0, 0));
    app.select_device(&ctx, "two");
    app.observe_hardware(ID, (1, 1), true);
    app.select_device(&ctx, ID);
    assert_eq!(editing(&app, ID), (1, 1));
    assert!(!app.is_busy());
}

#[test]
fn discovery_ignores_saved_records_and_collapses_only_repeated_endpoints() {
    let mut app = app();
    app.config.ensure_device("historical", KeyboardLayout::Iso);
    let d = descriptor(ID);
    finish(
        &mut app,
        JobEffect::Discover,
        JobValue::Devices(vec![d.clone(), d.clone()]),
    );
    assert_eq!(app.devices.len(), 1);
    app.selected_device_id = Some(ID.into());
    app.observe_hardware(ID, (0, 0), true);
    let mut conflicting = d.clone();
    conflicting.path = "/different".into();
    finish(
        &mut app,
        JobEffect::Discover,
        JobValue::Devices(vec![d, conflicting]),
    );
    assert!(app.selected_descriptor().is_none());
    assert!(!app.hardware_profiles.contains_key(ID));
}

use crate::app::render::{header_frame, press};
#[test]
fn settings_gear_is_at_window_edge_and_works_without_a_selected_device() {
    for width in [456., 1280., 1920.] {
        let ctx = egui::Context::default();
        let mut app = app();
        let labels = header_frame(&mut app, &ctx, width, vec![]);
        let pos = labels.iter().find(|(t, _)| t == "⚙").unwrap().1;
        assert!(
            pos.x > width - 68. && pos.x < width && pos.y < 60.,
            "{pos:?} at {width}"
        );
        for pressed in [true, false] {
            header_frame(&mut app, &ctx, width, press(pos, pressed));
        }
        assert_eq!(app.page, crate::app::Page::Settings);
        assert!(app.selected_device_id.is_none() && app.receiver.is_none());
    }
}

#[test]
fn rename_actions_are_distinct_and_bound_to_the_visible_pair() {
    for (index, title) in [(0, "Rename profile"), (1, "Rename layer")] {
        let ctx = egui::Context::default();
        let mut app = app();
        app.devices.push(descriptor(ID));
        observe(&mut app, ID, Some((0, 0)));
        app.select_device(&ctx, ID);
        let labels = header_frame(&mut app, &ctx, 1280., vec![]);
        let edits = labels.iter().filter(|(t, _)| t == "🖊").collect::<Vec<_>>();
        assert_eq!(edits.len(), 2);
        for pressed in [true, false] {
            header_frame(&mut app, &ctx, 1280., press(edits[index].1, pressed));
        }
        let labels = header_frame(&mut app, &ctx, 1280., vec![]);
        assert!(labels.iter().any(|(t, _)| t == title), "{labels:?}");
        observe(&mut app, ID, Some((1, 2)));
        let labels = header_frame(&mut app, &ctx, 1280., vec![]);
        assert!(!labels.iter().any(|(t, _)| t.starts_with("Rename ")));
        assert_eq!(editing(&app, ID), (1, 2));
        assert!(app.receiver.is_none());
    }
}

#[test]
fn failed_apply_is_a_failure_in_debug_until_disconnect() {
    let mut app = app();
    app.devices.push(descriptor(ID));
    app.selected_device_id = Some(ID.into());
    app.pending_target = Some(crate::app::state::PendingTarget {
        solid: None,
        submission: None,
        polling: None,
        id: ID.into(),
        path: "/not-a-device".into(),
        connection: 0,
        receipt: Some("Lighting · P1 / L1".into()),
    });
    let (sender, receiver) = std::sync::mpsc::channel();
    sender
        .send(JobFinished {
            effect: JobEffect::Tool,
            result: Err("Interrupted".into()),
        })
        .unwrap();
    app.receiver = Some(receiver);
    app.poll_job(&egui::Context::default());
    assert!(app.last_apply[ID].contains("Failed") && app.last_apply[ID].contains("Interrupted"));
    app.forget_connection(ID);
    assert!(!app.last_apply.contains_key(ID));
}

#[test]
fn saved_switch_review_excludes_drafts_and_rejects_stale_unknown_or_ambiguous_pairs() {
    use glospace_core::presets::PresetLighting;
    let mut app = app();
    app.devices.push(descriptor(ID));
    app.selected_device_id = Some(ID.into());
    let saved = app.saved_config.as_mut().unwrap().device_mut(ID).unwrap();
    // The last-open pair on disk is P1/L1. Never use those indices on a switch.
    let profile = &mut saved.profiles[2];
    profile.polling_rate_hz = 4000;
    profile.lighting_effect = Some(PresetLighting::Rainbow {
        brightness: 40,
        speed: 45,
    });
    profile.layers[1].input_latency_ms = 16;
    profile.layers[1].omit_travel = true;
    profile.layers[2].omit_latency = true;
    let before = app.saved_config.clone();
    app.config.device_mut(ID).unwrap().profiles[2].polling_rate_hz = 2000;
    observe(&mut app, ID, Some((0, 0)));
    observe(&mut app, ID, Some((2, 1)));
    assert!(app.saved_review(ID, 0, 0).is_err());
    let r = app.saved_review(ID, 2, 1).unwrap();
    assert_eq!((r.polling, r.latency, r.travel), (4000, Some(16), 0));
    assert!(r.lighting.join(" ").to_lowercase().contains("rainbow"));
    observe(&mut app, ID, Some((2, 2)));
    assert!(app.saved_review(ID, 2, 1).is_err());
    let next = app.saved_review(ID, 2, 2).unwrap();
    assert_eq!(next.lighting, r.lighting);
    assert_eq!((next.polling, next.latency, next.travel), (4000, None, 1));
    observe(&mut app, ID, None);
    assert!(app.saved_review(ID, 2, 2).is_err());
    observe(&mut app, ID, Some((2, 2)));
    let (_tx, rx) = std::sync::mpsc::channel();
    app.receiver = Some(rx);
    assert!(app.saved_review(ID, 2, 2).is_err());
    app.receiver = None;
    app.devices.push(descriptor("conflicting-id"));
    assert!(app.selected_descriptor().is_none());
    assert!(app.saved_review(ID, 2, 2).is_err());
    app.devices.pop();
    app.forget_connection(ID);
    assert!(app.saved_review(ID, 2, 2).is_err());
    assert_eq!(before, app.saved_config);
    assert!(app.receiver.is_none() && app.last_apply.is_empty() && app.save_after.is_none());
}

#[test]
fn future_monitor_snapshot_cannot_lock_out_subsequent_switches() {
    let mut app = app();
    app.selected_device_id = Some(ID.into());
    observe(&mut app, ID, Some((0, 0)));
    let mut future = app.last_monitor_status.clone().unwrap();
    future.observed_at = u64::MAX;
    future.devices[0].profile = Some(2);
    app.accept_monitor_status(Some(future));
    assert_eq!(editing(&app, ID), (0, 0));
    assert!(!app.hardware_profiles.contains_key(ID));
    observe(&mut app, ID, Some((1, 2)));
    assert_eq!(editing(&app, ID), (1, 2));
    assert!(app.receiver.is_none());
}

#[test]
fn proposed_restore_scope_needs_a_stable_transition_and_excludes_profile_work_on_layer_changes() {
    // Offline policy examples only. "recheck" stands for a fresh independent
    // confirmation, which two reads of one monitor publication cannot provide.
    // These are scopes for investigation. Nothing here authorizes a report.
    let mut app = app();
    app.devices.push(descriptor(ID));
    app.selected_device_id = Some(ID.into());
    let saved = app.saved_config.as_mut().unwrap().device_mut(ID).unwrap();
    saved.profiles[2].polling_rate_hz = 4000;
    saved.profiles[2].layers[2].omit_latency = true;
    saved.profiles[2].layers[1].omit_travel = true;
    observe(&mut app, ID, Some((0, 0)));
    let compare = |app: &GloSpaceApp,
                   previous: Option<(usize, usize)>,
                   candidate: (usize, usize),
                   recheck: (usize, usize),
                   connection: u64| {
        let old = previous?;
        if old == candidate
            || candidate != recheck
            || app
                .connection_generations
                .get(ID)
                .copied()
                .unwrap_or_default()
                != connection
        {
            return None;
        }
        let review = app.saved_review(ID, candidate.0, candidate.1).ok()?;
        let profile_scope =
            (old.0 != candidate.0).then_some((review.polling, review.lighting.len()));
        Some((profile_scope, review.travel, review.latency))
    };
    let a = (0, 0);
    let b = (2, 1);
    let c = (2, 2);
    assert_eq!(compare(&app, None, a, a, 0), None);
    assert_eq!(compare(&app, Some(a), a, a, 0), None);
    observe(&mut app, ID, Some((2, 1)));
    assert_eq!(
        compare(&app, Some(a), b, b, 0),
        Some((Some((4000, 1)), 0, Some(2)))
    );
    observe(&mut app, ID, Some((2, 2)));
    assert_eq!(compare(&app, Some(a), b, c, 0), None);
    assert_eq!(compare(&app, Some(a), b, b, 0), None);
    assert_eq!(compare(&app, Some(b), c, c, 0), Some((None, 1, None)));
    app.forget_connection(ID);
    app.selected_device_id = Some(ID.into());
    observe(&mut app, ID, Some((2, 2)));
    assert_eq!(compare(&app, Some(b), c, c, 0), None);
    assert!(app.receiver.is_none() && app.last_apply.is_empty());
}

#[test]
fn ambiguous_chain_and_monitor_gaps_cannot_revive_cached_rate_receipts() {
    let mut app = app();
    observe(&mut app, ID, Some((0, 0)));
    app.sent_rates.insert((ID.into(), 0), 4000);
    app.accept_monitor_status(None);
    assert!(app.sent_rates.is_empty());
    let mut status = app.last_monitor_status.clone().unwrap();
    let mut second = status.devices[0].clone();
    second.path = "another-path".into();
    let mut third = second.clone();
    third.id = "other".into();
    status.devices.extend([second, third]);
    app.accept_monitor_status(Some(status));
    assert!(app.hardware_profiles.is_empty());
    assert!(app.last_monitor_status.as_ref().unwrap().devices.is_empty());
}

#[test]
fn due_save_waits_for_worker_without_consuming_the_edit() {
    let mut app = app();
    let (_sender, receiver) = std::sync::mpsc::channel();
    app.receiver = Some(receiver);
    let now = std::time::Instant::now();
    app.save_after = Some(now);
    // Keep this test entirely outside runtime-file and observation paths.
    app.monitor_checked = Some(now);
    app.poll_maintenance();
    assert_eq!(app.save_after, Some(now));
    assert!(!app.save_failed);
}
