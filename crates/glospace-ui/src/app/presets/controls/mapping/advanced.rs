// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
use super::{Action, Keys, Library, Picker, Preset};
use eframe::egui;
use glospace_core::mapping::advanced::{base_usage, choices, Stroke, ToggleStyle};

#[derive(PartialEq, Eq, Clone, Copy)]
enum Kind {
    Standard,
    Dks,
    ModTap,
    Toggle,
}

impl Kind {
    fn of(action: Option<Action>) -> Self {
        match action {
            Some(Action::Dks { .. }) => Self::Dks,
            Some(Action::ModTap { .. }) => Self::ModTap,
            Some(Action::Toggle { .. }) => Self::Toggle,
            _ => Self::Standard,
        }
    }
}

/// Temporary picker inputs. Only a deliberate assignment or a change to an
/// existing uniform binding edits the surrounding preset draft.
#[derive(Clone)]
struct Form {
    selection: egui::Id,
    original: Option<Action>,
    kind: Kind,
    tap: Option<u8>,
    hold: Option<u8>,
    timeout_ms: u16,
    toggle: Option<u8>,
    style: ToggleStyle,
    threshold: u16,
    stages: [Option<Stroke>; 4],
}
impl Form {
    fn new(selection: egui::Id, original: Option<Action>, base: Option<u8>) -> Self {
        let mut form = Self {
            selection,
            original,
            kind: Kind::of(original),
            tap: base,
            hold: Some(224),
            timeout_ms: 200,
            toggle: base,
            style: ToggleStyle::Hold,
            threshold: 150,
            stages: [
                base.map(|usage| Stroke {
                    usage,
                    continuous: false,
                }),
                None,
                None,
                None,
            ],
        };
        match original {
            Some(Action::Dks {
                threshold_hundredths,
                stages,
            }) => {
                form.threshold = threshold_hundredths;
                form.stages = stages;
            }
            Some(Action::ModTap {
                tap,
                hold,
                timeout_ms,
            }) => {
                form.tap = Some(tap);
                form.hold = Some(hold);
                form.timeout_ms = timeout_ms;
            }
            Some(Action::Toggle { usage, style }) => {
                form.toggle = Some(usage);
                form.style = style;
            }
            _ => {}
        }
        form
    }

    fn action(&self) -> Option<Action> {
        Some(match self.kind {
            Kind::Dks => Action::Dks {
                threshold_hundredths: self.threshold,
                stages: self.stages,
            },
            Kind::Standard => return None,
            Kind::ModTap => Action::ModTap {
                tap: self.tap?,
                hold: self.hold?,
                timeout_ms: self.timeout_ms,
            },
            Kind::Toggle => Action::Toggle {
                usage: self.toggle?,
                style: self.style,
            },
        })
    }

    fn stage_choice(&mut self, ui: &mut egui::Ui, i: usize) {
        let titles = [
            "↓ First press",
            "↓ Deep press",
            "↑ Deep release",
            "↑ Final release",
        ];
        ui.strong(titles[i]);
        let mut usage = self.stages[i].map(|s| s.usage);
        let name = choices().find_map(|(id, name)| (Some(id) == usage).then_some(name));
        let allow_skip = i >= 2 || self.stages[i ^ 1].is_some() || usage.is_none();
        egui::ComboBox::from_id_salt("output")
            .width(ui.available_width().min(160.))
            .selected_text(name.unwrap_or("Skip"))
            .show_ui(ui, |ui| {
                ui.add_enabled_ui(allow_skip, |ui| {
                    crate::app::theme::choice(ui, &mut usage, None, "Skip");
                })
                .response
                .on_disabled_hover_text("Keep at least one press action.");
                for (id, name) in choices() {
                    let used =
                        self.stages.iter().enumerate().any(|(other, stage)| {
                            other != i && stage.is_some_and(|s| s.usage == id)
                        });
                    ui.add_enabled_ui(!used, |ui| {
                        crate::app::theme::choice(ui, &mut usage, Some(id), name);
                    })
                    .response
                    .on_disabled_hover_text("Already assigned to another stage.");
                }
            });
        let stage = &mut self.stages[i];
        *stage = usage.map(|usage| Stroke {
            usage,
            continuous: stage.is_some_and(|s| s.continuous),
        });
        if let Some(s) = stage {
            if i < 3 {
                ui.checkbox(&mut s.continuous, "Continuous").on_hover_text(
                    "Request a held output during this stage. Leave off for a single action.",
                );
            } else {
                ui.small("Single");
            }
        }
    }

    fn edit_dks(&mut self, ui: &mut egui::Ui, key: &str) -> Option<Action> {
        ui.horizontal_wrapped(|ui| {
            ui.label("First threshold");
            // Display the effective step. Rendering an imported sub-step must never edit it.
            let mut step = (self.threshold + 5) / 10;
            if crate::app::theme::slider(
                ui,
                egui::Slider::new(&mut step, 5..=25)
                    .custom_formatter(|n, _| format!("{:.1}", n / 10.))
                    .custom_parser(|s| s.parse::<f64>().ok().map(|mm| (mm * 10.).round()))
                    .suffix(" mm"),
            )
            .changed()
            {
                self.threshold = step * 10;
            }
            ui.small("Shares key travel settings with Performance.");
        });
        let columns = if ui.available_width() >= 610. { 4 } else { 2 };
        for start in (0..4).step_by(columns) {
            ui.columns(columns, |row| {
                for (offset, cell) in row.iter_mut().enumerate() {
                    let i = start + offset;
                    cell.push_id(i, |ui| self.stage_choice(ui, i));
                }
            });
        }
        let action = self.action()?;
        if let Err(message) = action.plan_for(glospace_core::model::KeyboardLayout::Iso, key) {
            ui.label(message);
            return None;
        }
        if Kind::of(self.original) == Kind::Dks {
            return (Some(action) != self.original).then_some(action);
        }
        ui.button("Assign DKS").clicked().then_some(action)
    }

    fn edit(&mut self, ui: &mut egui::Ui) -> Option<Action> {
        ui.horizontal_wrapped(|ui| {
            let editing = Kind::of(self.original) == self.kind;
            match self.kind {
                Kind::ModTap => {
                    key_choice(ui, "Tap", &mut self.tap);
                    key_choice(ui, "Hold", &mut self.hold);
                    ui.label("Hold threshold");
                    ui.add(
                        egui::DragValue::new(&mut self.timeout_ms)
                            .range(10..=1000)
                            .suffix(" ms"),
                    );
                }
                Kind::Toggle => {
                    key_choice(ui, "Output", &mut self.toggle);
                    for style in [ToggleStyle::Hold, ToggleStyle::Retrigger] {
                        crate::app::theme::choice(ui, &mut self.style, style, style.label());
                    }
                }
                Kind::Standard | Kind::Dks => return None,
            }
            let action = self.action();
            if editing {
                return action.filter(|a| Some(*a) != self.original);
            }
            let label = if self.kind == Kind::ModTap {
                "Assign Mod Tap"
            } else {
                "Assign Toggle"
            };
            if ui
                .add_enabled(action.is_some(), egui::Button::new(label))
                .clicked()
            {
                action
            } else {
                None
            }
        })
        .inner
    }
}

fn key_choice(ui: &mut egui::Ui, label: &str, usage: &mut Option<u8>) {
    ui.label(label);
    let name = choices().find_map(|(id, name)| (*usage == Some(id)).then_some(name));
    egui::ComboBox::from_id_salt(label)
        .width(113.)
        .selected_text(name.unwrap_or("Choose key"))
        .show_ui(ui, |ui| {
            for (id, name) in choices() {
                crate::app::theme::choice(ui, usage, Some(id), name);
            }
        });
}

pub(super) fn picker(
    ui: &mut egui::Ui,
    preset: &Preset,
    keys: &Keys,
    filters: &mut Picker,
    macros: &Library,
) -> Option<Action> {
    let first = keys.first()?;
    let original = preset
        .bindings
        .get(first)
        .copied()
        .filter(|a| keys.iter().all(|k| preset.bindings.get(k) == Some(a)));
    let selection = egui::Id::new(keys);
    let id = ui.make_persistent_id("compound");
    let mut form = ui
        .data(|d| d.get_temp::<Form>(id))
        .filter(|f| f.selection == selection && f.original == original)
        .unwrap_or_else(|| {
            Form::new(
                selection,
                original,
                if keys.len() == 1 {
                    base_usage(first)
                } else {
                    None
                },
            )
        });
    let can_toggle = keys.iter().all(|k| base_usage(k).is_some());
    ui.horizontal_wrapped(|ui| {
        crate::app::theme::choice(ui, &mut form.kind, Kind::Standard, "Standard");
        crate::app::theme::choice(ui, &mut form.kind, Kind::ModTap, "Mod Tap");
        ui.add_enabled_ui(can_toggle, |ui| {
            crate::app::theme::choice(ui, &mut form.kind, Kind::Toggle, "Toggle");
        })
        .response
        .on_disabled_hover_text("Toggle needs a known original key for every selection.");
        crate::app::theme::choice(ui, &mut form.kind, Kind::Dks, "Dynamic Keystrokes");
    });
    let action = if form.kind == Kind::Standard {
        super::picker(ui, filters, macros)
    } else if form.kind == Kind::Dks {
        form.edit_dks(ui, first)
    } else {
        let action = form.edit(ui);
        if form.kind == Kind::Toggle {
            ui.small(match form.style {
                ToggleStyle::Hold => "A tap can keep the output held until the next press.",
                ToggleStyle::Retrigger => "A tap can repeat the output until the next press.",
            });
        }
        action
    };
    ui.data_mut(|d| d.insert_temp(id, form));
    action
}

#[test]
fn dynamic_stages_fit_tiled_and_wide_editors_without_mutating_the_draft() {
    let action = Action::Dks {
        threshold_hundredths: 155,
        stages: [4, 5, 6, 7].map(|usage| {
            Some(Stroke {
                usage,
                continuous: usage == 4,
            })
        }),
    };
    for (width, scale) in [(330., 1.), (590., 1.5), (960., 2.)] {
        let ctx = egui::Context::default();
        let mut form = Form::new(egui::Id::new("selection"), Some(action), Some(69));
        for _ in 0..3 {
            let mut input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(width, 500.),
                )),
                ..Default::default()
            };
            input
                .viewports
                .get_mut(&egui::ViewportId::ROOT)
                .unwrap()
                .native_pixels_per_point = Some(scale);
            let mut out = ctx.run_ui(input, |ui| {
                assert_eq!(form.edit_dks(ui, "F12"), None);
                assert_eq!(form.action(), Some(action));
            });
            out.textures_delta.clear();
            let stages = out
                .shapes
                .iter()
                .filter_map(|s| {
                    if let egui::Shape::Text(t) = &s.shape {
                        if t.galley.text().starts_with(['↓', '↑']) {
                            assert!(t.pos.x + t.galley.size().x <= width + 1.);
                            return Some(t.pos);
                        }
                    }
                    None
                })
                .collect::<Vec<_>>();
            assert_eq!(stages.len(), 4);
            assert_eq!(stages[0].y == stages[3].y, width >= 610.);
        }
    }
}
