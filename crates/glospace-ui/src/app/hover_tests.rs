// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
//! Pointing at a control may recolor it but never moves it or its neighbors.
use super::{
    render::{header_frame, press},
    simulation, GloSpaceApp, Page,
};
use crate::model::{AppConfig, KeyboardLayout, Theme};
use eframe::egui::{self, Pos2};

fn fixture(page: Page, theme: Theme) -> GloSpaceApp {
    let mut config = AppConfig::default();
    config.ensure_device("fixture", KeyboardLayout::Iso);
    config.preferences.theme = theme;
    let path = "fixture-only/profiles.json".into();
    let mut app = GloSpaceApp::from_config(config, path, String::new(), true);
    app.devices = vec![simulation::descriptor()];
    app.selected_device_id = Some("fixture".into());
    app.sync_editors();
    app.observe_hardware("fixture", (0, 0), true);
    app.page = page;
    app
}

/// Every label drawn at rest must still be drawn at the same place.
fn assert_still(rest: &[(String, Pos2)], now: &[(String, Pos2)], context: &str) {
    for (text, at) in rest {
        assert!(
            now.iter().any(|(t, p)| t == text && p.distance(*at) < 0.01),
            "{context} moved {text:?} from {at:?}: {:?}",
            now.iter().filter(|(t, _)| t == text).collect::<Vec<_>>()
        );
    }
}

#[test]
fn hovering_any_labelled_control_leaves_every_label_in_place() {
    let pages = Page::DEVICE_PAGES.map(|(page, _)| page);
    std::thread::scope(|threads| {
        for page in pages.into_iter().chain([Page::Settings]) {
            threads.spawn(move || {
                for (theme, width) in [
                    (Theme::Dark, 1080.),
                    (Theme::Dark, 560.),
                    (Theme::Light, 1080.),
                ] {
                    let mut app = fixture(page, theme);
                    let ctx = egui::Context::default();
                    let mut frame = |events| header_frame(&mut app, &ctx, width, events);
                    for _ in 0..3 {
                        frame(vec![egui::Event::PointerGone]);
                    }
                    let rest = frame(vec![]);
                    assert!(rest.len() > 8);
                    for (label, at) in &rest {
                        // egui styles a control from its previous response.
                        frame(vec![egui::Event::PointerMoved(*at)]);
                        frame(vec![]);
                        let context = format!("{page:?} {theme:?} {width}: hovering {label:?}");
                        assert_still(&rest, &frame(vec![]), &context);
                    }
                    frame(vec![egui::Event::PointerGone]);
                    assert_still(&rest, &frame(vec![]), "leaving");
                }
            });
        }
    });
}

#[test]
fn hovering_a_dropdown_entry_leaves_the_list_in_place() {
    for theme in [Theme::Dark, Theme::Light] {
        let mut app = fixture(Page::Overview, theme);
        let ctx = egui::Context::default();
        let mut frame = |events| header_frame(&mut app, &ctx, 1080., events);
        frame(vec![]);
        let find = |labels: &[(String, Pos2)], text: &str| {
            labels.iter().find(|(t, _)| t == text).unwrap().1
        };
        let button = find(&frame(vec![]), "Profile 1");
        frame(press(button, true));
        frame(press(button, false));
        for _ in 0..12 {
            frame(vec![]);
        }
        let rest = frame(vec![]);
        for entry in ["Profile 2", "Profile 3"] {
            let at = find(&rest, entry);
            frame(vec![egui::Event::PointerMoved(at)]);
            frame(vec![]);
            assert_still(&rest, &frame(vec![]), entry);
        }
    }
}
