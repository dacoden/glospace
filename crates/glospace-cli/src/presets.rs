// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
use crate::color::{parse_rgb_color, RgbColor};
use clap::{Args, Subcommand};
use glospace_core::{
    model::{default_config_path, AppConfig, KeyboardLayout},
    presets::{
        preset_plan, Color, KeyOverride, OuterEffect, OuterEffectSettings, OuterPalette,
        OuterPaletteSettings, Preset, PresetKind, PresetLighting,
    },
};
use std::path::PathBuf;

#[derive(Args)]
pub(crate) struct Presets {
    /// Software configuration path. No preset management command opens HID.
    #[arg(long, global = true)]
    config: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Args)]
struct EffectArgs {
    id: String,
    #[arg(long, value_parser = parse_rgb_color)]
    color: RgbColor,
    /// Base gain 0–100. Positive values round up to 10, 15, …, 100.
    #[arg(long, value_parser = clap::value_parser!(u8).range(0..=100))]
    brightness: u8,
    /// Use original CORE percentages. CORE 100% can be dimmer than 95%.
    #[arg(long)]
    core_brightness: bool,
    #[arg(long, value_parser = clap::value_parser!(u8).range(0..=100))]
    speed: u8,
}

impl EffectArgs {
    fn save(
        &self,
        config: &mut AppConfig,
        effect: impl FnOnce(Color, u8) -> PresetLighting,
    ) -> Result<(), String> {
        let color = Color {
            rgb: [self.color.red, self.color.green, self.color.blue],
            brightness: crate::cli::brightness_input(self.brightness, self.core_brightness)?
                .core_percent(),
        };
        save_effect(config, &self.id, effect(color, self.speed))
    }
}

#[derive(Args)]
struct PaletteArgs {
    id: String,
    /// Base gain 0–100. Positive values round up to 10, 15, …, 100.
    #[arg(long, value_parser = clap::value_parser!(u8).range(0..=100))]
    brightness: u8,
    /// Use original CORE percentages. CORE 100% can be dimmer than 95%.
    #[arg(long)]
    core_brightness: bool,
    #[arg(long, value_parser = clap::value_parser!(u8).range(1..=100))]
    speed: u8,
}

impl PaletteArgs {
    fn level(&self) -> Result<u8, String> {
        Ok(crate::cli::brightness_input(self.brightness, self.core_brightness)?.core_percent())
    }
}

fn save_effect(config: &mut AppConfig, id: &str, effect: PresetLighting) -> Result<(), String> {
    let mut preset = config
        .presets
        .get(id)
        .ok_or_else(|| format!("Preset not found: {id}"))?
        .clone();
    if preset.kind != PresetKind::Lighting
        || !matches!(
            preset.lighting,
            None | Some(
                PresetLighting::Off {}
                    | PresetLighting::GloriousMode { .. }
                    | PresetLighting::AcidMode { .. }
                    | PresetLighting::Rainbow { .. }
                    | PresetLighting::HeartbeatSensor { .. }
                    | PresetLighting::Surmount { .. }
                    | PresetLighting::LinkedBreathing { .. }
                    | PresetLighting::SpiralingWave { .. }
                    | PresetLighting::Matrix2 { .. }
                    | PresetLighting::Matrix3 { .. }
                    | PresetLighting::Wave1 { .. }
                    | PresetLighting::FastRunWithoutTrace { .. }
                    | PresetLighting::DigitalTimes { .. }
                    | PresetLighting::Kamehemeha { .. }
                    | PresetLighting::Pingpong { .. }
                    | PresetLighting::Wave2 { .. }
                    | PresetLighting::RippleGraff { .. }
                    | PresetLighting::PassWithoutTrace { .. }
            )
        )
    {
        return Err("Choose an empty or single-effect Lighting preset".into());
    }
    preset.lighting = Some(effect);
    save_lighting(config, id, preset)
}

fn save_lighting(config: &mut AppConfig, id: &str, preset: Preset) -> Result<(), String> {
    let descriptions = preset_plan(&preset, 0, 0)?.descriptions();
    config.update_preset(id, preset)?;
    for line in descriptions {
        println!("{line}");
    }
    Ok(())
}

#[derive(Subcommand)]
enum Command {
    /// Save defaults locally on an empty, per-key or composition ISO Lighting preset.
    SetComposition {
        id: String,
        #[arg(long, value_parser = parse_rgb_color)]
        keybed: RgbColor,
        /// Direct override RGB scaling, 0–100
        #[arg(long)]
        keybed_brightness: u8,
        #[arg(long, value_parser = parse_rgb_color)]
        outer: RgbColor,
        /// Shared base gain, 0–100
        #[arg(long)]
        outer_brightness: u8,
        /// Pulse both strips and any unpinned badge. Omit both mode options to retain the saved mode.
        #[arg(long, value_parser = clap::value_parser!(u8).range(0..=100), conflicts_with="outer_solid")]
        outer_breathing_speed: Option<u8>,
        /// Return the outer base to steady lighting.
        #[arg(long)]
        outer_solid: bool,
        /// Interpret outer brightness in CORE units instead
        #[arg(long)]
        core_brightness: bool,
    },
    /// Animate both strips behind ISO key and badge overrides.
    #[command(visible_alias = "set-outer-wave")]
    SetOuterEffect {
        #[command(flatten)]
        args: EffectArgs,
        #[arg(long, value_parser = ["wave-1", "wave-2", "spiraling-wave", "matrix-2", "matrix-3", "pingpong", "digital-times", "kamehemeha", "ripple-graff", "fast-run-without-trace"])]
        effect: String,
    },
    /// Set a built-in palette on an existing ISO composition, keeping the stored RGB.
    SetOuterPalette {
        #[command(flatten)]
        args: PaletteArgs,
        #[arg(long, value_parser = ["acid-mode", "rainbow", "glorious-mode", "heartbeat-sensor"])]
        effect: String,
    },
    /// Edit a key or Badge in an ISO composition or complete per-key Lighting preset.
    #[command(visible_alias = "set-override")]
    SetCompositionKey {
        id: String,
        key: String,
        #[arg(long, value_parser = parse_rgb_color, required_unless_present_any=["remove","mode","brightness"], conflicts_with="remove")]
        color: Option<RgbColor>,
        /// Direct RGB scale, or peak for Breathing. Omit to keep the value (new keys default to 100).
        #[arg(long, conflicts_with = "remove", value_parser = clap::value_parser!(u8).range(0..=100))]
        brightness: Option<u8>,
        /// Omit to keep the current mode. Breathing keys and badge pulse together.
        #[arg(long,value_parser=["steady","breathing"],conflicts_with="remove")]
        mode: Option<String>,
        #[arg(long)]
        remove: bool,
    },
    /// List immutable original performance templates
    Templates,
    /// Create an editable copy of an original performance template
    FromTemplate {
        template: String,
        id: String,
        name: String,
    },
    /// Restore original performance values into an existing custom preset (local only)
    RestoreTemplate {
        id: String,
        template: String,
    },
    /// List all software presets (not onboard profiles)
    List,
    Show {
        id: String,
    },
    /// Create an empty preset. Use duplicate for an editable starter.
    Create {
        id: String,
        name: String,
        #[arg(long, value_parser = ["iso", "ansi"], default_value = "iso")]
        layout: String,
        #[arg(long, value_parser = ["performance", "lighting", "mapping"], default_value = "performance")]
        kind: String,
    },
    /// Save Off locally. Masks per-key lighting without clearing overrides.
    SetOff {
        id: String,
    },
    /// Edit Glorious Mode locally. Chromatic palette.
    SetGloriousMode(PaletteArgs),
    /// Edit Acid Mode locally. Chromatic palette.
    SetAcidMode(PaletteArgs),
    /// Edit Rainbow locally. Chromatic palette.
    SetRainbow(PaletteArgs),
    /// Edit Heartbeat Sensor locally. No selectable color.
    SetHeartbeatSensor(PaletteArgs),
    /// Preview only. Single color and speed 1–100. Animation unknown.
    SetSurmount(EffectArgs),
    /// Save linked Breathing locally. Use preset apply for a confirmed device write.
    SetBreathing(EffectArgs),
    /// Edit Wave #1 locally.
    #[command(name = "set-wave-1")]
    SetWave1(EffectArgs),
    /// Edit Wave #2 locally.
    #[command(name = "set-wave-2")]
    SetWave2(EffectArgs),
    /// Edit a Spiraling Wave lighting preset.
    #[command(name = "set-spiraling-wave")]
    SetSpiralingWave(EffectArgs),
    /// Edit a Matrix 2 lighting preset.
    #[command(name = "set-matrix-2")]
    SetMatrix2(EffectArgs),
    /// Edit a Matrix 3 lighting preset.
    #[command(name = "set-matrix-3")]
    SetMatrix3(EffectArgs),
    /// Edit a Fast Run Without Trace preset.
    SetFastRunWithoutTrace(EffectArgs),
    /// Edit a Digital Times preset locally.
    SetDigitalTimes(EffectArgs),
    /// Edit a Kamehemeha preset locally.
    SetKamehemeha(EffectArgs),
    /// Edit a Pingpong preset locally.
    SetPingpong(EffectArgs),
    /// Edit an offline Ripple Graff lighting preset.
    SetRippleGraff(EffectArgs),
    /// Edit an offline Pass Without Trace lighting preset.
    SetPassWithoutTrace(EffectArgs),
    /// Preview the saved preset offline (profile/layer are 1–3).
    Preview {
        id: String,
        #[arg(long, default_value_t = 1, value_parser = clap::value_parser!(u8).range(1..=3))]
        profile: u8,
        #[arg(long, default_value_t = 1, value_parser = clap::value_parser!(u8).range(1..=3))]
        layer: u8,
    },
    Duplicate {
        source: String,
        id: String,
        name: String,
    },
    Rename {
        id: String,
        name: String,
    },
    /// Replace a preset from a validated portable file, retaining its ID/mappings
    Update {
        id: String,
        file: PathBuf,
    },
    /// Import under a new ID; never replace an existing preset
    Import {
        id: String,
        file: PathBuf,
    },
    /// Export to a NEW file; existing files are never overwritten
    Export {
        id: String,
        file: PathBuf,
    },
    Delete {
        id: String,
    },
    /// Assign locally only. Profile/layer are 1–3 here, unlike older raw commands.
    Assign {
        id: String,
        #[arg(long)]
        device_id: String,
        #[arg(long, value_parser = clap::value_parser!(u8).range(1..=3))]
        profile: u8,
        #[arg(long, default_value_t = 1, value_parser = clap::value_parser!(u8).range(1..=3))]
        layer: u8,
    },
    Unassign {
        #[arg(long, value_parser = ["performance", "lighting", "mapping"], default_value = "performance")]
        kind: String,
        #[arg(long)]
        device_id: String,
        #[arg(long, value_parser = clap::value_parser!(u8).range(1..=3))]
        profile: u8,
    },
    Mappings,
    /// Preview the operation plan for a selected target
    Apply {
        id: String,
        #[arg(long)]
        device_id: String,
        #[arg(long, value_parser = clap::value_parser!(u8).range(1..=3))]
        profile: u8,
        #[arg(long, default_value_t = 1, value_parser = clap::value_parser!(u8).range(1..=3))]
        layer: u8,
        /// Explicitly authorize writes. Effects cannot be backed up/read back automatically.
        #[arg(long, hide = !glospace_protocol::shared_solid_enabled())]
        confirm: bool,
    },
}

impl Presets {
    pub(crate) fn run(&self, device_path: Option<&str>) -> Result<(), String> {
        let path = self.config.clone().unwrap_or_else(default_config_path);
        let mut config = AppConfig::load(&path)?;
        let expected = config.clone();
        let get = |id: &str| {
            expected
                .presets
                .get(id)
                .ok_or_else(|| format!("Preset not found: {id}"))
        };
        match &self.command {
            Command::Templates => {
                for (id, preset) in glospace_core::presets::performance_templates() {
                    println!("{id}\t{}", preset.name);
                }
                return Ok(());
            }
            Command::FromTemplate { template, id, name } => {
                let mut preset = glospace_core::presets::performance_templates()
                    .remove(template)
                    .ok_or("Unknown performance template")?;
                preset.name = name.clone();
                config.insert_preset(id, preset)?;
            }
            Command::RestoreTemplate { id, template } => config.restore_template(id, template)?,
            Command::List => {
                for (id, preset) in &config.presets {
                    println!(
                        "{id}\t{}\t{}\t{}",
                        preset.kind.label(),
                        preset.name,
                        preset.layout.label()
                    );
                }
                return Ok(());
            }
            Command::Show { id } => {
                println!("{}", get(id)?.to_json()?);
                return Ok(());
            }
            Command::Create {
                id,
                name,
                layout,
                kind,
            } => {
                let mut preset = Preset::empty(name, KeyboardLayout::from_label(layout));
                preset.kind = if kind == "mapping" {
                    PresetKind::Mapping
                } else if kind == "lighting" {
                    PresetKind::Lighting
                } else {
                    PresetKind::Performance
                };
                config.insert_preset(id, preset)?
            }
            Command::SetComposition {
                id,
                keybed,
                outer,
                keybed_brightness,
                outer_brightness,
                outer_breathing_speed,
                outer_solid,
                core_brightness,
            } => {
                let mut preset = get(id)?.clone();
                preset.set_composition(
                    Color {
                        rgb: [keybed.red, keybed.green, keybed.blue],
                        brightness: *keybed_brightness,
                    },
                    Color {
                        rgb: [outer.red, outer.green, outer.blue],
                        brightness: crate::cli::brightness_input(
                            *outer_brightness,
                            *core_brightness,
                        )?
                        .core_percent(),
                    },
                )?;
                if let Some(PresetLighting::StaticComposition {
                    outer_breathing_speed: speed,
                    outer_palette,
                    outer_effect,
                    ..
                }) = &mut preset.lighting
                {
                    if *outer_solid || outer_breathing_speed.is_some() {
                        *speed = *outer_breathing_speed;
                        *outer_palette = None;
                        *outer_effect = None;
                    }
                }
                save_lighting(&mut config, id, preset)?;
            }
            Command::SetOuterPalette { args, effect } => {
                let mut preset = get(&args.id)?.clone();
                let Some(PresetLighting::StaticComposition {
                    outer,
                    outer_breathing_speed,
                    outer_palette,
                    outer_effect,
                    ..
                }) = &mut preset.lighting
                else {
                    return Err("Choose an existing static keybed composition".into());
                };
                let effect = match effect.as_str() {
                    "acid-mode" => OuterPalette::AcidMode,
                    "rainbow" => OuterPalette::Rainbow,
                    "glorious-mode" => OuterPalette::GloriousMode,
                    "heartbeat-sensor" => OuterPalette::HeartbeatSensor,
                    _ => return Err("Unknown outer palette".into()),
                };
                outer.brightness = args.level()?;
                *outer_breathing_speed = None;
                *outer_effect = None;
                *outer_palette = Some(OuterPaletteSettings {
                    effect,
                    speed: args.speed,
                });
                save_lighting(&mut config, &args.id, preset)?;
            }
            Command::SetOuterEffect { args, effect } => {
                let mut preset = get(&args.id)?.clone();
                let Some(PresetLighting::StaticComposition {
                    outer,
                    outer_breathing_speed,
                    outer_palette,
                    outer_effect,
                    ..
                }) = &mut preset.lighting
                else {
                    return Err("Choose an existing static keybed composition".into());
                };
                let effect = match effect.as_str() {
                    "wave-1" => OuterEffect::Wave1,
                    "wave-2" => OuterEffect::Wave2,
                    "spiraling-wave" => OuterEffect::SpiralingWave,
                    "matrix-2" => OuterEffect::Matrix2,
                    "matrix-3" => OuterEffect::Matrix3,
                    "pingpong" => OuterEffect::Pingpong,
                    "digital-times" => OuterEffect::DigitalTimes,
                    "kamehemeha" => OuterEffect::Kamehemeha,
                    "ripple-graff" => OuterEffect::RippleGraff,
                    "fast-run-without-trace" => OuterEffect::FastRunWithoutTrace,
                    _ => return Err("Unknown outer effect".into()),
                };
                outer.rgb = [args.color.red, args.color.green, args.color.blue];
                outer.brightness =
                    crate::cli::brightness_input(args.brightness, args.core_brightness)?
                        .core_percent();
                *outer_breathing_speed = None;
                *outer_palette = None;
                *outer_effect = Some(OuterEffectSettings {
                    effect,
                    speed: args.speed,
                });
                save_lighting(&mut config, &args.id, preset)?;
            }
            Command::SetCompositionKey {
                id,
                key,
                color,
                brightness,
                mode,
                remove,
            } => {
                let mut preset = get(id)?.clone();
                if preset.layout != KeyboardLayout::Iso || preset.kind != PresetKind::Lighting {
                    return Err("Choose a wired ISO Lighting preset".into());
                }
                if !remove && preset.lighting.is_none() {
                    preset.lighting = Some(PresetLighting::PerKey {
                        keys: Default::default(),
                    });
                }
                let keys = match &mut preset.lighting {
                    Some(
                        PresetLighting::StaticComposition { keys, .. }
                        | PresetLighting::PerKey { keys },
                    ) => keys,
                    _ => return Err("Choose an empty, per-key or composition preset".into()),
                };
                if *remove {
                    keys.remove(key).ok_or("No custom override for this key")?;
                } else {
                    let entry = match keys.entry(key.clone()) {
                        std::collections::btree_map::Entry::Occupied(e) => e.into_mut(),
                        std::collections::btree_map::Entry::Vacant(e) => {
                            let rgb = color.as_ref().ok_or("Supply --color for a new override")?;
                            e.insert(KeyOverride {
                                rgb: [rgb.red, rgb.green, rgb.blue],
                                brightness: 100,
                                breathing: false,
                            })
                        }
                    };
                    if let Some(rgb) = color {
                        entry.rgb = [rgb.red, rgb.green, rgb.blue];
                    }
                    if let Some(value) = brightness {
                        entry.brightness = *value;
                    }
                    if let Some(mode) = mode {
                        entry.breathing = mode == "breathing";
                    }
                }
                if keys.is_empty() && matches!(preset.lighting, Some(PresetLighting::PerKey { .. }))
                {
                    preset.lighting = None;
                }
                save_lighting(&mut config, id, preset)?;
            }
            Command::SetOff { id } => save_effect(&mut config, id, PresetLighting::Off {})?,
            Command::SetGloriousMode(args) => save_effect(
                &mut config,
                &args.id,
                PresetLighting::GloriousMode {
                    brightness: args.level()?,
                    speed: args.speed,
                },
            )?,
            Command::SetAcidMode(args) => save_effect(
                &mut config,
                &args.id,
                PresetLighting::AcidMode {
                    brightness: args.level()?,
                    speed: args.speed,
                },
            )?,
            Command::SetRainbow(args) => save_effect(
                &mut config,
                &args.id,
                PresetLighting::Rainbow {
                    brightness: args.level()?,
                    speed: args.speed,
                },
            )?,
            Command::SetHeartbeatSensor(args) => save_effect(
                &mut config,
                &args.id,
                PresetLighting::HeartbeatSensor {
                    brightness: args.level()?,
                    speed: args.speed,
                },
            )?,
            Command::SetSurmount(args) => args.save(&mut config, |color, speed| {
                PresetLighting::Surmount { color, speed }
            })?,
            Command::SetBreathing(args) => args.save(&mut config, |color, speed| {
                PresetLighting::LinkedBreathing { color, speed }
            })?,
            Command::SetWave1(args) => args.save(&mut config, |color, speed| {
                PresetLighting::Wave1 { color, speed }
            })?,
            Command::SetWave2(args) => args.save(&mut config, |color, speed| {
                PresetLighting::Wave2 { color, speed }
            })?,
            Command::SetSpiralingWave(args) => args.save(&mut config, |color, speed| {
                PresetLighting::SpiralingWave { color, speed }
            })?,
            Command::SetMatrix2(args) => args.save(&mut config, |color, speed| {
                PresetLighting::Matrix2 { color, speed }
            })?,
            Command::SetMatrix3(args) => args.save(&mut config, |color, speed| {
                PresetLighting::Matrix3 { color, speed }
            })?,
            Command::SetFastRunWithoutTrace(args) => args.save(&mut config, |color, speed| {
                PresetLighting::FastRunWithoutTrace { color, speed }
            })?,
            Command::SetDigitalTimes(args) => args.save(&mut config, |color, speed| {
                PresetLighting::DigitalTimes { color, speed }
            })?,
            Command::SetKamehemeha(args) => args.save(&mut config, |color, speed| {
                PresetLighting::Kamehemeha { color, speed }
            })?,
            Command::SetPingpong(args) => args.save(&mut config, |color, speed| {
                PresetLighting::Pingpong { color, speed }
            })?,
            Command::SetRippleGraff(args) => args.save(&mut config, |color, speed| {
                PresetLighting::RippleGraff { color, speed }
            })?,
            Command::SetPassWithoutTrace(args) => args.save(&mut config, |color, speed| {
                PresetLighting::PassWithoutTrace { color, speed }
            })?,
            Command::Preview { id, profile, layer } => {
                for description in preset_plan(get(id)?, profile - 1, layer - 1)?.descriptions() {
                    println!("{description}");
                }
                println!(
                    "Offline preview for profile {profile}, layer {layer}. No hardware access."
                );
                return Ok(());
            }
            Command::Duplicate { source, id, name } => config.duplicate_preset(source, id, name)?,
            Command::Rename { id, name } => config.rename_preset(id, name)?,
            Command::Update { id, file } => config.update_preset(id, Preset::import(file)?)?,
            Command::Import { id, file } => {
                let ids = config.import_presets(id, glospace_core::presets::read_import(file)?)?;
                println!("Imported: {}", ids.join(", "));
            }
            Command::Export { id, file } => {
                get(id)?.export(file)?;
                println!("Exported {}", file.display());
                return Ok(());
            }
            Command::Delete { id } => config.delete_preset(id)?,
            Command::Assign {
                id,
                device_id,
                profile,
                layer,
            } => config.assign_preset(device_id, profile - 1, id, layer - 1)?,
            Command::Unassign {
                device_id,
                profile,
                kind,
            } => config.unassign_preset_kind(
                if kind == "mapping" {
                    PresetKind::Mapping
                } else if kind == "lighting" {
                    PresetKind::Lighting
                } else {
                    PresetKind::Performance
                },
                device_id,
                profile - 1,
            )?,
            Command::Mappings => {
                let mut summary = serde_json::json!({"performance": config.preset_assignments, "lighting": config.lighting_preset_assignments});
                if !config.mapping_preset_assignments.is_empty() {
                    summary["mapping"] = serde_json::json!(config.mapping_preset_assignments);
                }
                println!(
                    "{}",
                    serde_json::to_string_pretty(&summary).map_err(|e| e.to_string())?
                );
                return Ok(());
            }
            Command::Apply {
                id,
                device_id,
                profile,
                layer,
                confirm,
            } => {
                let preset = get(id)?;
                let planner = glospace_core::planner::Planner::new(
                    &expected,
                    device_id,
                    (profile - 1, layer - 1),
                )?;
                let plan = planner.review(preset)?;
                println!("Target: {device_id}, profile {profile}, layer {layer}. Omitted groups stay unchanged.");
                for description in plan.descriptions() {
                    println!("{description}");
                }
                let operations = match plan.into_manual() {
                    Ok(ops) => ops,
                    Err(reason) if *confirm => return Err(reason),
                    Err(reason) => {
                        println!("Preview only: no HID access. {reason}");
                        return Ok(());
                    }
                };
                if matches!(
                    preset.lighting,
                    Some(PresetLighting::StaticComposition { .. })
                ) {
                    println!("Only custom keys saved in this preset survive the replacement. Keep the target active. No automatic backup or rollback.");
                } else if matches!(preset.lighting, Some(PresetLighting::PerKey { .. })) {
                    println!("Replaces the entire override table. Omitted keys and badge expose the current base. No automatic backup or rollback.");
                } else if matches!(
                    preset.lighting,
                    Some(PresetLighting::LinkedBreathing { .. })
                ) {
                    println!("One effect report replaces the linked base effect. Keep the target active. No automatic backup or rollback.");
                } else if matches!(
                    preset.lighting,
                    Some(
                        PresetLighting::Off {}
                            | PresetLighting::GloriousMode { .. }
                            | PresetLighting::AcidMode { .. }
                            | PresetLighting::Rainbow { .. }
                            | PresetLighting::HeartbeatSensor { .. }
                            | PresetLighting::SpiralingWave { .. }
                            | PresetLighting::Matrix2 { .. }
                            | PresetLighting::Matrix3 { .. }
                            | PresetLighting::FastRunWithoutTrace { .. }
                            | PresetLighting::DigitalTimes { .. }
                            | PresetLighting::Kamehemeha { .. }
                            | PresetLighting::Pingpong { .. }
                            | PresetLighting::Wave1 { .. }
                            | PresetLighting::Wave2 { .. }
                            | PresetLighting::RippleGraff { .. }
                            | PresetLighting::PassWithoutTrace { .. }
                    )
                ) {
                    println!("One keybed report replaces the base effect. Keep the target active. No automatic backup or rollback.");
                } else {
                    println!("Lighting can replace effects or override tables; no automatic backup or rollback. Latency and polling can affect other contexts. Actuation also enables custom HE mode. Keep the target active throughout application.");
                }
                if *confirm {
                    glospace_core::shared_solid::permitted(&operations)?;
                    let device = glospace_core::discover_devices()?
                        .into_iter()
                        .find(|d| d.id == *device_id)
                        .ok_or("Exact device is not connected")?;
                    if device_path.is_some_and(|p| p != device.path) {
                        return Err("--device-path does not match --device-id".into());
                    }
                    if !operations.is_empty() {
                        let target = config
                            .ensure_device(device_id, KeyboardLayout::from_label(&device.layout));
                        preset.record_applied(
                            target,
                            usize::from(profile - 1),
                            usize::from(layer - 1),
                        )?;
                        config.validate_presets()?;
                    }
                    let guard = expected.lock_revision(&path)?;
                    println!(
                        "{}",
                        glospace_core::presets::apply_preset(
                            &expected,
                            preset,
                            &device,
                            profile - 1,
                            layer - 1,
                            &mut |stage| println!("{}.", stage.label()),
                        )?
                    );
                    drop(guard);
                    if config != expected {
                        config
                            .save_if_unchanged(&path, &expected)
                            .map_err(|error| {
                                format!(
                                    "Commands sent, but profile settings were not saved: {error}"
                                )
                            })?;
                    }
                } else {
                    if glospace_core::shared_solid::permitted(&operations).is_err() {
                        println!(
                            "Preview only: no HID access. --confirm cannot apply this preset in this alpha."
                        );
                        return Ok(());
                    }
                    println!("Preview only: no HID access. Add --confirm to apply. GloSpace cannot restore the earlier settings.");
                }
                return Ok(());
            }
        }
        config.save_if_unchanged(&path, &expected)?;
        println!(
            "Saved locally to {}. No hardware writes or automatic application.",
            path.display()
        );
        Ok(())
    }
}
