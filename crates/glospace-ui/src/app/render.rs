// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
use super::{GloSpaceApp, Page};
use eframe::egui::{self, Color32};

impl GloSpaceApp {
    pub(super) fn workspace(&mut self, ui: &mut egui::Ui) {
        let preferences = self.config.preferences;
        super::views::settings::presentation(ui, preferences);
        let dark = ui.visuals().dark_mode;
        let style = ui.style_mut();
        style.spacing.item_spacing = egui::vec2(9., if preferences.compact { 4. } else { 7. });
        style.spacing.button_padding = egui::vec2(10., if preferences.compact { 3. } else { 6. });
        style.spacing.interact_size.y = if preferences.compact { 24. } else { 29. };
        style
            .text_styles
            .insert(egui::TextStyle::Small, egui::FontId::proportional(12.));
        style
            .text_styles
            .insert(egui::TextStyle::Body, egui::FontId::proportional(14.));
        style
            .text_styles
            .insert(egui::TextStyle::Button, egui::FontId::proportional(14.));
        if dark {
            style.visuals.widgets.noninteractive.fg_stroke.color = Color32::from_rgb(195, 202, 216);
            style.visuals.panel_fill = Color32::from_rgb(23, 26, 33);
            style.visuals.faint_bg_color = Color32::from_rgb(32, 36, 45);
            style.visuals.widgets.inactive.bg_fill = Color32::from_rgb(45, 50, 62);
            style.visuals.widgets.inactive.weak_bg_fill = Color32::from_rgb(45, 50, 62);
            style.visuals.selection.bg_fill = Color32::from_rgb(53, 76, 108);
            style.visuals.selection.stroke.color = Color32::from_rgb(167, 223, 248);
        }
        let margin = ((ui.available_width() - 1040.) / 2.).max(14.);
        ui.painter()
            .rect_filled(ui.max_rect(), 0., ui.visuals().panel_fill);
        if self.capture_frame(ui) {
            return;
        }
        ui.add_space(9.);
        self.header(ui, margin);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.;
            ui.add_space(margin);
            ui.vertical(|ui| {
                ui.set_width((ui.available_width() - margin).max(340.));
                ui.spacing_mut().item_spacing.x = 9.;
                self.context_bar(ui);
                ui.separator();
                if self.saved_config.is_none() {
                    ui.colored_label(
                        ui.visuals().error_fg_color,
                        "Could not read the profile file. Saving and Apply disabled.",
                    );
                }
                let now = std::time::Instant::now();
                if self.notice.as_ref().is_some_and(|(_, until)| now >= *until) {
                    self.notice = None;
                }
                let footer =
                    self.job_label.is_some() || !self.status.is_empty() || self.notice.is_some();
                let h = (ui.available_height() - if footer { 40. } else { 12. }).max(160.);
                egui::Frame::new()
                    .fill(ui.visuals().faint_bg_color)
                    .inner_margin(13)
                    .corner_radius(10)
                    .show(ui, |ui| {
                        self.page_body(ui, h - 26.);
                    });
                if footer {
                    ui.horizontal(|ui| {
                        if let Some(label) = &self.job_label {
                            ui.spinner();
                            ui.label(format!("{label}…"));
                        } else if !self.status.is_empty() {
                            if ui.small_button("×").on_hover_text("Dismiss").clicked() {
                                self.status.clear();
                            }
                            ui.add(egui::Label::new(&self.status).truncate())
                                .on_hover_text(&self.status);
                        } else if let Some((message, until)) = &self.notice {
                            ui.ctx()
                                .request_repaint_after(until.saturating_duration_since(now));
                            ui.label(message);
                        }
                    });
                }
            });
        });
    }
    fn page_body(&mut self, ui: &mut egui::Ui, height: f32) {
        use glospace_core::presets::PresetKind;
        match self.page {
            Page::Macros => return self.macros_page(ui, height),
            Page::Mapping => return self.editor_page(ui, PresetKind::Mapping, height),
            Page::Lighting => return self.editor_page(ui, PresetKind::Lighting, height),
            Page::Performance => return self.editor_page(ui, PresetKind::Performance, height),
            _ => {}
        }
        // Scroll areas inherit their parent's layout. The navigation's horizontal
        // row must not turn an entire page into one row of off-screen widgets.
        let context = if self.page == Page::Settings {
            None
        } else {
            self.editor_context()
        };
        egui::ScrollArea::vertical()
            .id_salt((self.page, &context))
            .max_height(height)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.set_width(ui.available_width());
                    // Keep focused editors isolated between drafts and pages.
                    ui.push_id((context, self.page), |ui| match self.page {
                        Page::Overview => self.overview_ui(ui),
                        Page::Performance | Page::Lighting | Page::Mapping | Page::Macros => {
                            unreachable!()
                        }
                        Page::Firmware => self.firmware_ui(ui),
                        Page::Settings => self.settings_ui(ui),
                    });
                    ui.add_space(24.0);
                });
            });
    }
}

impl eframe::App for GloSpaceApp {
    #[cfg(target_os = "linux")]
    fn raw_input_hook(&mut self, _: &egui::Context, input: &mut egui::RawInput) {
        self.pacer.pace(input);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.poll_maintenance();
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_secs(2));
        if self.save_after.is_some() {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(500));
        }
        self.poll_job(ui.ctx());
        self.refresh_pending_inventory(ui.ctx());
        if self.is_busy() {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(100));
        }

        self.workspace(ui);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if self.save_after.is_some() {
            self.save_config(false);
        }
    }
}

#[cfg(test)]
pub(super) fn header_frame(
    app: &mut GloSpaceApp,
    ctx: &egui::Context,
    width: f32,
    events: Vec<egui::Event>,
) -> Vec<(String, egui::Pos2)> {
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(width, 1800.),
            )),
            events,
            ..Default::default()
        },
        |ui| {
            for glyph in ['⚙', '🖊'] {
                assert!(
                    ui.fonts_mut(|f| f.has_glyph(&egui::FontId::proportional(14.), glyph)),
                    "missing {glyph}"
                );
            }
            app.workspace(ui);
        },
    );
    output.textures_delta.clear();
    output
        .shapes
        .into_iter()
        .filter_map(|s| match s.shape {
            egui::Shape::Text(t) => {
                Some((t.galley.text().to_owned(), t.pos + t.galley.size() * 0.5))
            }
            _ => None,
        })
        .collect()
}

#[cfg(test)]
pub(super) fn press(pos: egui::Pos2, pressed: bool) -> Vec<egui::Event> {
    vec![
        egui::Event::PointerMoved(pos),
        egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{backend::DeviceDescriptor, model::AppConfig};

    #[test]
    fn page_content_stacks_at_compact_and_wide_sizes() {
        for width in [470.0, 1280.0] {
            let mut app = GloSpaceApp::from_config(
                AppConfig::default(),
                "/not-a-config".into(),
                "Test".into(),
                true,
            );
            app.page = Page::Firmware;
            app.selected_device_id = Some("fixture".into());
            app.devices.push(DeviceDescriptor {
                id: "fixture".into(),
                path: "/not-a-device".into(),
                name: "Fixture".into(),
                device_type: "keyboard".into(),
                layout: "ISO".into(),
                vendor_id: 0x342d,
                product_id: 0xe3f0,
            });
            let context = egui::Context::default();
            let mut output = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(width, 780.0),
                    )),
                    ..Default::default()
                },
                |ui| {
                    app.workspace(ui);
                },
            );
            output.textures_delta.clear();
            let position = |wanted| {
                output
                    .shapes
                    .iter()
                    .rev()
                    .find_map(|shape| {
                        if let egui::Shape::Text(text) = &shape.shape {
                            (text.galley.text() == wanted).then_some(text.pos)
                        } else {
                            None
                        }
                    })
                    .unwrap_or_else(|| panic!("Missing visible text: {wanted}"))
            };
            // Search backwards to skip the navigation's matching label.
            let page_heading = position("Firmware");
            let detail = position("Firmware information unavailable");
            assert!(
                detail.y > page_heading.y + 10.0,
                "Page inherited horizontal layout at width {width}"
            );
            assert!((detail.x - page_heading.x).abs() < 2.0);
            assert!(app.receiver.is_none());
        }
    }
}

#[cfg(test)]
mod preferences_tests {
    use super::*;
    use crate::model::{AppConfig, PreviewRate, Theme};

    #[test]
    fn settings_are_global_and_render_without_a_device_or_job() {
        let mut app = GloSpaceApp::from_config(
            AppConfig::default(),
            "/not-a-config".into(),
            String::new(),
            true,
        );
        app.page = Page::Settings;
        let ctx = egui::Context::default();
        for theme in [Theme::Light, Theme::Dark, Theme::System] {
            app.config.preferences.theme = theme;
            app.config.preferences.core_brightness = theme == Theme::Light;
            app.config.preferences.preview_rate = PreviewRate::Disabled;
            let original = app.config.clone();
            for _ in 0..2 {
                let mut out = ctx.run_ui(Default::default(), |ui| {
                    app.workspace(ui);
                    assert_eq!(crate::app::brightness::core_mode(ui), theme == Theme::Light);
                    assert_eq!(
                        crate::app::views::settings::preview_rate(ui),
                        PreviewRate::Disabled
                    );
                });
                out.textures_delta.clear();
                assert!(out.shapes.iter().any(
                    |s| matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()=="Appearance")
                ));
                assert_eq!(app.page, Page::Settings);
                assert!(app.receiver.is_none() && app.save_after.is_none());
                assert_eq!(app.config, original);
            }
        }
    }
}
