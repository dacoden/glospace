// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
//! What the preset toolbar says, where it says it, and which edits count.
use super::{drafts::equivalent, *};
use crate::app::{simulation, state::Page};
use egui::Rect;
use glospace_core::{model::AppConfig, presets::Color};

fn lighting(name: &str, scope: PresetLighting) -> Preset {
    let mut preset = Preset::empty(name, KeyboardLayout::Iso);
    preset.kind = PresetKind::Lighting;
    preset.lighting = Some(scope);
    preset
}
fn rainbow(brightness: u8, speed: u8) -> PresetLighting {
    PresetLighting::Rainbow { brightness, speed }
}
fn blue(brightness: u8) -> Color {
    Color {
        rgb: [0, 80, 255],
        brightness,
    }
}

/// A real library file in a private folder, removed at the end of the test.
struct Fixture {
    folder: std::path::PathBuf,
    ctx: egui::Context,
}
impl Fixture {
    fn new(name: &str) -> (Self, GloSpaceApp) {
        let folder =
            std::env::temp_dir().join(format!("glospace-feedback-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let mut config = AppConfig::default();
        config.ensure_device("fixture", KeyboardLayout::Iso);
        for (id, name, raw) in [("one", "One", 85), ("two", "Two", 40)] {
            config
                .insert_preset(id, lighting(name, rainbow(raw, 45)))
                .unwrap();
        }
        let fixture = Self {
            folder,
            ctx: egui::Context::default(),
        };
        let mut app = fixture.open(config);
        // Write the starting library through the ordinary save path.
        app.saved_config = Some(AppConfig::default());
        app.save_config(None);
        assert!(!app.save_failed, "{}", app.status);
        (fixture, app)
    }
    fn open(&self, config: AppConfig) -> GloSpaceApp {
        let path = self.folder.join("profiles.json");
        let mut app = GloSpaceApp::from_config(config, path, String::new(), true);
        app.devices.push(simulation::descriptor());
        app.selected_device_id = Some("fixture".into());
        app.sync_editors();
        app.observe_hardware("fixture", (0, 0), true);
        app.page = Page::Lighting;
        app.lighting_preset_editor.selected = "one".into();
        app
    }
    fn restart(&self) -> GloSpaceApp {
        self.open(AppConfig::load(&self.folder.join("profiles.json")).unwrap())
    }
    fn frame(
        &self,
        app: &mut GloSpaceApp,
        width: f32,
        events: Vec<egui::Event>,
    ) -> Vec<(String, Rect)> {
        let mut output = self.ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(width, 800.),
                )),
                events,
                ..Default::default()
            },
            |ui| app.workspace(ui),
        );
        output.textures_delta.clear();
        output
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::Shape::Text(t) => Some((
                    t.galley.text().to_owned(),
                    Rect::from_min_size(t.pos, t.galley.size()),
                )),
                _ => None,
            })
            .collect()
    }
    fn text(&self, app: &mut GloSpaceApp) -> Vec<(String, Rect)> {
        // One settling frame: editor height is measured from the previous one.
        self.frame(app, 1080., vec![]);
        self.frame(app, 1080., vec![])
    }
    fn click(&self, app: &mut GloSpaceApp, label: &str) {
        let at = find(&self.text(app), label).expect(label).center();
        for pressed in [true, false] {
            self.frame(app, 1080., crate::app::render::press(at, pressed));
        }
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}
fn find(text: &[(String, Rect)], label: &str) -> Option<Rect> {
    text.iter().find(|t| t.0 == label).map(|t| t.1)
}
fn edit(app: &mut GloSpaceApp, id: &str, scope: PresetLighting) {
    let mut draft = app.config.presets[id].clone();
    draft.lighting = Some(scope);
    app.lighting_preset_editor.drafts.insert(id.into(), draft);
}

#[test]
fn an_edit_counts_exactly_when_the_keyboard_request_changes() {
    let level = |raw: u8| raw.div_ceil(5);
    for a in 0..=100u8 {
        for b in 0..=100u8 {
            let same = level(a) == level(b);
            let check = |x: PresetLighting, y: PresetLighting| {
                assert_eq!(
                    equivalent(&lighting("L", x), &lighting("L", y)),
                    same,
                    "{a} and {b}"
                );
            };
            check(
                PresetLighting::Solid { color: blue(a) },
                PresetLighting::Solid { color: blue(b) },
            );
            check(
                PresetLighting::Zones {
                    keybed: None,
                    side: Some(blue(a)),
                },
                PresetLighting::Zones {
                    keybed: None,
                    side: Some(blue(b)),
                },
            );
            let ping = |speed| PresetLighting::Pingpong {
                color: blue(40),
                speed,
            };
            check(ping(a), ping(b));
            if a > 0 && b > 0 {
                check(rainbow(85, a), rainbow(85, b));
            }
        }
    }
    // Same numbers, different effect or color, are always edits.
    let base = lighting("L", rainbow(85, 45));
    for other in [
        PresetLighting::GloriousMode {
            brightness: 85,
            speed: 45,
        },
        PresetLighting::Solid { color: blue(85) },
        PresetLighting::Off {},
    ] {
        assert!(!equivalent(&lighting("L", other), &base));
    }
}

#[test]
fn unsaved_sits_beside_the_edit_icon_without_moving_anything() {
    let (fixture, mut app) = Fixture::new("layout");
    for width in [560., 820., 1920.] {
        edit(&mut app, "one", rainbow(85, 45));
        fixture.frame(&mut app, width, vec![]);
        let clean = fixture.frame(&mut app, width, vec![]);
        assert!(find(&clean, "Unsaved").is_none() && find(&clean, "Saved").is_none());
        edit(&mut app, "one", rainbow(85, 60));
        fixture.frame(&mut app, width, vec![]);
        let dirty = fixture.frame(&mut app, width, vec![]);
        let (label, name) = (
            find(&dirty, "Unsaved").unwrap(),
            find(&dirty, "One").unwrap(),
        );
        assert!(
            (label.center().y - name.center().y).abs() < 3.,
            "same row at {width}: {label:?} {name:?}"
        );
        assert!(label.left() > name.right() && label.right() < width - 130.);
        for fixed in ["One", "Shared effect", "Speed %", "Save"] {
            assert_eq!(find(&clean, fixed), find(&dirty, fixed), "{width} {fixed}");
        }
        assert!(!dirty
            .iter()
            .any(|t| t.0.contains("Unsaved ·") || t.0 == "Unchanged"));
    }
}

#[test]
fn saved_is_brief_scoped_and_never_claims_an_apply() {
    let (fixture, mut app) = Fixture::new("saved");
    edit(&mut app, "one", rainbow(90, 60));
    assert!(find(&fixture.text(&mut app), "Unsaved").is_some());
    fixture.click(&mut app, "Save");
    let text = fixture.text(&mut app);
    assert!(find(&text, "Saved").is_some() && find(&text, "Unsaved").is_none());
    assert!(!text
        .iter()
        .any(|t| t.0.contains("Applied") || t.0.contains("sent")));
    assert!(app.last_apply.is_empty() && app.apply_feedback.is_none() && app.sent_rates.is_empty());

    // Neither another preset, another editor nor another page repeats it.
    app.lighting_preset_editor.selected = "two".into();
    assert!(find(&fixture.text(&mut app), "Saved").is_none());
    app.lighting_preset_editor.selected.clear();
    assert!(find(&fixture.text(&mut app), "Saved").is_none());
    app.lighting_preset_editor.selected = "one".into();
    for page in [
        Page::Performance,
        Page::Mapping,
        Page::Macros,
        Page::Overview,
    ] {
        app.page = page;
        assert!(find(&fixture.text(&mut app), "Saved").is_none());
    }
    app.page = Page::Lighting;
    assert!(find(&fixture.text(&mut app), "Saved").is_some());

    // A new edit replaces it at once, and time removes it.
    edit(&mut app, "one", rainbow(90, 80));
    let text = fixture.text(&mut app);
    assert!(find(&text, "Unsaved").is_some() && find(&text, "Saved").is_none());
    edit(&mut app, "one", rainbow(90, 60));
    app.notice.as_mut().unwrap().until = Some(std::time::Instant::now());
    assert!(find(&fixture.text(&mut app), "Saved").is_none() && app.notice.is_none());

    // Reopening finds the saved values and no old message.
    let mut app = fixture.restart();
    assert_eq!(app.config.presets["one"].lighting, Some(rainbow(90, 60)));
    let text = fixture.text(&mut app);
    assert!(find(&text, "Saved").is_none() && find(&text, "Unsaved").is_none());
    assert!(app.status.is_empty());
}

#[test]
fn switching_between_clean_and_edited_presets_keeps_each_draft() {
    let (fixture, mut app) = Fixture::new("switch");
    edit(&mut app, "one", rainbow(85, 80));
    for _ in 0..2 {
        app.lighting_preset_editor.selected = "one".into();
        assert!(find(&fixture.text(&mut app), "Unsaved").is_some());
        app.lighting_preset_editor.selected = "two".into();
        assert!(find(&fixture.text(&mut app), "Unsaved").is_none());
    }
    edit(&mut app, "two", rainbow(60, 45));
    assert!(find(&fixture.text(&mut app), "Unsaved").is_some());
    // Saving one leaves the other's draft and the file entry for it alone.
    fixture.click(&mut app, "Save");
    assert!(find(&fixture.text(&mut app), "Unsaved").is_none());
    app.lighting_preset_editor.selected = "one".into();
    assert!(find(&fixture.text(&mut app), "Unsaved").is_some());
    let stored = fixture.restart().config.presets;
    assert_eq!(stored["two"].lighting, Some(rainbow(60, 45)));
    assert_eq!(stored["one"].lighting, Some(rainbow(85, 45)));
    // Returning to the saved value by hand clears the label.
    edit(&mut app, "one", rainbow(85, 45));
    assert!(find(&fixture.text(&mut app), "Unsaved").is_none());
}

#[test]
fn an_older_off_step_preset_opens_clean_and_is_not_rewritten() {
    let (fixture, mut app) = Fixture::new("legacy");
    let old = lighting("Old", rainbow(83, 43));
    app.config.insert_preset("old", old.clone()).unwrap();
    app.save_config(None);
    let mut app = fixture.restart();
    app.lighting_preset_editor.selected = "old".into();
    let text = fixture.text(&mut app);
    assert!(find(&text, "Unsaved").is_none());
    // The controls show what the keyboard would use.
    assert!(find(&text, "90").is_some() && find(&text, "45").is_some());
    assert_eq!(app.lighting_preset_editor.drafts["old"], old);
    // Renaming saves the new name and the original request.
    app.lighting_preset_editor
        .drafts
        .get_mut("old")
        .unwrap()
        .name = "Renamed".into();
    fixture.click(&mut app, "Save");
    let stored = &fixture.restart().config.presets["old"];
    assert_eq!(
        (stored.name.as_str(), &stored.lighting),
        ("Renamed", &old.lighting)
    );
}

#[test]
fn observation_policy_still_saves_locally_and_explains_apply() {
    let (fixture, mut app) = Fixture::new("policy");
    edit(&mut app, "one", rainbow(50, 45));
    fixture.click(&mut app, "Apply");
    if !glospace_core::MANUAL_CONFIGURATION {
        assert!(app.receiver.is_none() && app.apply_feedback.is_none());
        assert!(find(
            &fixture.text(&mut app),
            glospace_core::shared_solid::NOT_IN_THIS_BUILD
        )
        .is_some());
        assert!(find(&fixture.text(&mut app), "Unsaved").is_some());
        fixture.click(&mut app, "Save");
        assert!(find(&fixture.text(&mut app), "Saved").is_some());
    }
}

fn solid(rgb: [u8; 3]) -> PresetLighting {
    let color = Color {
        rgb,
        brightness: 40,
    };
    PresetLighting::Zones {
        keybed: Some(color),
        side: None,
    }
}

#[test]
fn first_solid_shows_the_notice_once_and_only_then_applies() {
    use glospace_core::shared_solid::{NOTICE, NOTICE_TITLE};
    let (fixture, mut app) = Fixture::new("notice");
    app.solid_notice_accepted = false;
    edit(&mut app, "one", solid([0, 255, 0]));
    fixture.click(&mut app, "Apply");
    if !glospace_core::shared_solid_enabled() {
        assert!(find(&fixture.text(&mut app), NOTICE_TITLE).is_none());
        assert!(app.simulation.profiles.is_empty());
        return;
    }
    let shown = fixture.text(&mut app);
    assert!(find(&shown, NOTICE_TITLE).is_some());
    assert_eq!(
        shown.iter().filter(|(t, _)| NOTICE.contains(&&**t)).count(),
        NOTICE.len()
    );
    assert!(app.simulation.profiles.is_empty());
    fixture.click(&mut app, "Cancel");
    assert!(!app.solid_notice_accepted && app.simulation.profiles.is_empty());
    fixture.click(&mut app, "Apply");
    fixture.click(&mut app, "I understand, apply");
    assert!(app.solid_notice_accepted && app.solid_notice.is_none());
    assert_eq!(app.simulation.profiles.len(), 1);
    // Later changes ask nothing.
    app.simulation.profiles.clear();
    edit(&mut app, "one", solid([0, 0, 255]));
    fixture.click(&mut app, "Apply");
    assert!(find(&fixture.text(&mut app), NOTICE_TITLE).is_none());
    assert_eq!(app.simulation.profiles.len(), 1);
}

#[test]
fn a_solid_reports_its_stage_and_result_without_claiming_storage() {
    use crate::app::{
        state::{PendingTarget, Scope},
        JobFinished, JobValue,
    };
    use glospace_core::{
        shared_solid::{Stage, COMPLETED},
        Stop,
    };
    use std::sync::{atomic::Ordering, mpsc, Arc};
    for (result, stop, expected) in [
        (Ok(()), false, COMPLETED),
        (
            Err("Nothing was sent. Busy"),
            false,
            "Nothing was sent. Busy",
        ),
        (
            Err("Result unclear."),
            true,
            "Result unclear. Do not apply again.",
        ),
    ] {
        let (fixture, mut app) = Fixture::new("stages");
        edit(&mut app, "one", solid([0, 255, 0]));
        fixture.text(&mut app);
        let owner = fixture
            .ctx
            .data(|d| d.get_temp(egui::Id::new("apply-owner")))
            .unwrap();
        app.pending_target = Some(PendingTarget {
            solid: Some(Scope::Preset(PresetKind::Lighting, "one".into())),
            submission: None,
            id: "fixture".into(),
            path: app.devices[0].path.clone(),
            connection: 0,
            polling: None,
            receipt: Some("Solid".into()),
        });
        let (send, receive) = mpsc::channel();
        app.receiver = Some(receive);
        let stage = Arc::new(std::sync::atomic::AtomicU8::new(Stage::Checking as u8));
        app.solid_stage = Some(stage.clone());
        app.apply_feedback = Some(crate::app::state::ApplyFeedback::Applying(owner));
        for (now, button) in [
            (Stage::Checking, "Applying"),
            (Stage::Processing, "Processing"),
        ] {
            stage.store(now as u8, Ordering::Relaxed);
            app.hold_close(&fixture.ctx);
            let shown = fixture.text(&mut app);
            assert!(find(&shown, button).is_some(), "{shown:?}");
            assert!(shown.iter().any(|(t, _)| t.starts_with(now.label())));
        }
        if stop {
            app.stop = Some(Stop {
                reason: "Fixture",
                recoverable: true,
            });
        }
        send.send(JobFinished {
            effect: JobEffect::Tool,
            result: result
                .map(|_| JobValue::Message("done".into()))
                .map_err(str::to_owned),
        })
        .unwrap();
        app.poll_job(&fixture.ctx);
        app.hold_close(&fixture.ctx);
        let shown = fixture.text(&mut app);
        assert!(find(&shown, expected).is_some(), "{expected} {shown:?}");
        assert_eq!(find(&shown, "Keyboard access is paused.").is_some(), stop);
        assert!(app.solid_stage.is_none() && app.job_label.is_none());
        assert_eq!(
            fixture
                .ctx
                .data(|d| d.get_temp::<bool>(egui::Id::new("apply-enabled"))),
            Some(!stop && result.is_err() && glospace_core::shared_solid_enabled()),
        );
    }
}

#[test]
fn the_window_waits_for_a_running_solid_before_closing() {
    let (fixture, mut app) = Fixture::new("close");
    let commands = |app: &mut GloSpaceApp, close: bool| {
        let mut input = egui::RawInput::default();
        if close {
            input
                .viewports
                .entry(egui::ViewportId::ROOT)
                .or_default()
                .events
                .push(egui::ViewportEvent::Close);
        }
        let mut output = fixture.ctx.run_ui(input, |ui| app.hold_close(ui.ctx()));
        output.textures_delta.clear();
        output.viewport_output[&egui::ViewportId::ROOT]
            .commands
            .clone()
    };
    use egui::ViewportCommand::{CancelClose, Close};
    assert!(!commands(&mut app, true).contains(&CancelClose));
    app.solid_stage = Some(Default::default());
    assert!(commands(&mut app, true).contains(&CancelClose));
    assert!(app.job_label.as_ref().unwrap().contains("Closing"));
    assert!(commands(&mut app, false).is_empty());
    app.solid_stage = None;
    assert!(commands(&mut app, false).contains(&Close));
    assert!(!commands(&mut app, false).contains(&Close));
    // An unclear result keeps the window open to explain it.
    app.solid_stage = Some(Default::default());
    commands(&mut app, true);
    app.solid_stage = None;
    app.stop = Some(glospace_core::Stop {
        reason: "Fixture",
        recoverable: true,
    });
    assert!(!commands(&mut app, false).contains(&Close));
}

#[test]
fn a_solid_does_not_need_the_observer_but_never_overrides_what_it_saw() {
    use glospace_core::shared_solid_enabled;
    let solid = PresetLighting::Zones {
        keybed: Some(blue(40)),
        side: None,
    };
    let (fixture, mut app) = Fixture::new("no-observer");
    let enabled = |app: &mut GloSpaceApp, lighting: &PresetLighting| {
        edit(app, "one", lighting.clone());
        let shown = fixture.text(app);
        let on = fixture
            .ctx
            .data(|d| d.get_temp::<bool>(egui::Id::new("apply-enabled")));
        (
            on == Some(true),
            shown.iter().any(|(t, _)| t.starts_with("GloSpace checks")),
        )
    };
    assert_eq!(enabled(&mut app, &solid), (shared_solid_enabled(), false));
    // What the maintenance does every two seconds without an observer.
    app.accept_monitor_status(None);
    assert!(app.hardware_profiles.is_empty());
    let unknown = enabled(&mut app, &solid);
    assert_eq!(unknown, (shared_solid_enabled(), shared_solid_enabled()));
    assert!(!enabled(&mut app, &rainbow(40, 45)).0);
    // A profile that is known to be another one still blocks.
    app.observe_hardware("fixture", (1, 0), false);
    assert_eq!(enabled(&mut app, &solid), (false, false));
}
