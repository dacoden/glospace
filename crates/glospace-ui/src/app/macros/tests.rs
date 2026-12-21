// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::app::{
    render::{header_frame, press},
    Page,
};
use glospace_core::{model::KeyboardLayout, DeviceDescriptor};
fn fixture() -> GloSpaceApp {
    let mut cfg = AppConfig::default();
    cfg.ensure_device("board", KeyboardLayout::Iso);
    let mut app = GloSpaceApp::from_config(cfg, "/unused".into(), String::new(), true);
    app.selected_device_id = Some("board".into());
    app.devices.push(DeviceDescriptor {
        id: "board".into(),
        path: "fixture://offline".into(),
        name: "Board".into(),
        layout: "ISO".into(),
        device_type: "keyboard".into(),
        vendor_id: 0x342d,
        product_id: 0xe3f0,
    });
    app.page = Page::Macros;
    app.observe_hardware("board", (0, 0), true);
    app.macro_editor.draft = Some(Draft::new(
        MacroId::fresh(),
        Sequence {
            name: "Example".into(),
            events: vec![],
        },
        false,
    ));
    app
}
fn click(ctx: &egui::Context, app: &mut GloSpaceApp, name: &str) {
    for _ in 0..3 {
        header_frame(app, ctx, 1100., vec![]);
    }
    let labels = header_frame(app, ctx, 1100., vec![]);
    let pos = labels
        .iter()
        .find(|(t, _)| t == name)
        .unwrap_or_else(|| panic!("{name} missing {labels:?}"))
        .1;
    for down in [true, false] {
        header_frame(app, ctx, 1100., press(pos, down));
    }
}
fn key(pressed: bool) -> egui::Event {
    egui::Event::Key {
        key: egui::Key::A,
        physical_key: Some(egui::Key::A),
        pressed,
        repeat: false,
        modifiers: Default::default(),
    }
}
#[test]
fn explicit_record_stop_reorder_and_focus_loss_never_save_or_dispatch() {
    let ctx = egui::Context::default();
    let mut app = fixture();
    let before = app.config.clone();
    header_frame(&mut app, &ctx, 1100., vec![key(true), key(false)]);
    assert!(app
        .macro_editor
        .draft
        .as_ref()
        .unwrap()
        .seq
        .events
        .is_empty());
    click(&ctx, &mut app, "Record keys");
    assert!(app.macro_editor.capture.is_some());
    header_frame(
        &mut app,
        &ctx,
        1100.,
        vec![key(true), egui::Event::Text("ignored".into()), key(false)],
    );
    click(&ctx, &mut app, "Stop recording");
    let seq = &mut app.macro_editor.draft.as_mut().unwrap().seq;
    assert_eq!(seq.events.len(), 2);
    assert_eq!(seq.events[0].delay_ms, 1);
    assert!(seq.encode().is_ok());
    modify(&mut seq.events, 1, Edit::Move(0));
    assert!(seq.encode().is_err());
    modify(&mut seq.events, 0, Edit::Move(1));
    modify(&mut seq.events, 1, Edit::Duplicate);
    assert!(seq.encode().is_err());
    modify(&mut seq.events, 2, Edit::Remove);
    let original = seq.clone();
    click(&ctx, &mut app, "Record keys");
    header_frame(&mut app, &ctx, 1100., vec![key(true)]);
    header_frame(
        &mut app,
        &ctx,
        1100.,
        vec![egui::Event::WindowFocused(false), key(false)],
    );
    assert!(app.macro_editor.capture.is_none());
    assert_eq!(original, app.macro_editor.draft.as_ref().unwrap().seq);
    assert_eq!(before, app.config);
    assert!(app.receiver.is_none() && app.save_after.is_none());
}
#[test]
fn draft_fits_tiled_and_wide_workspace() {
    for (w, h, dpi) in [(456., 620., 1.), (820., 720., 1.5), (1920., 1080., 2.)] {
        let ctx = egui::Context::default();
        let mut app = fixture();
        for _ in 0..3 {
            let mut input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(w, h),
                )),
                ..Default::default()
            };
            input
                .viewports
                .get_mut(&egui::ViewportId::ROOT)
                .unwrap()
                .native_pixels_per_point = Some(dpi);
            let mut out = ctx.run_ui(input, |ui| app.workspace(ui));
            out.textures_delta.clear();
            let labels = out
                .shapes
                .iter()
                .filter_map(|s| {
                    if let egui::Shape::Text(t) = &s.shape {
                        Some((t.galley.text(), t.pos))
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>();
            for name in ["Record keys", "Save", "Name", "Tap"] {
                let pos = labels
                    .iter()
                    .find(|(t, _)| *t == name)
                    .unwrap_or_else(|| panic!("{name} {w} {labels:?}"))
                    .1;
                assert!(pos.x < w - 12. && pos.y < h - 10., "{w} {name} {pos:?}");
                if name == "Save" {
                    assert!(pos.y > h - 90., "{w} {pos:?}");
                }
            }
        }
    }
}
