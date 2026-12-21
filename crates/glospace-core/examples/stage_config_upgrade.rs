// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
//! Offline migration rehearsal. Never opens HID or overwrites either input or output.
use glospace_core::model::AppConfig;
use std::{fs, io::Write, path::PathBuf};

fn main() -> Result<(), String> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() != 2 {
        return Err("Usage: stage_config_upgrade INPUT NEW_OUTPUT (no hardware access)".into());
    }
    let input = PathBuf::from(&args[0]);
    let output = PathBuf::from(&args[1]);
    // AppConfig::load intentionally accepts missing files in the app; a migration
    // rehearsal must instead require a real input and preserve its exact bytes.
    let before = fs::read(&input).map_err(|e| e.to_string())?;
    let config = AppConfig::load(&input)?;
    if fs::read(&input).map_err(|e| e.to_string())? != before {
        return Err("Input changed during migration; retry from a stable backup".into());
    }
    let serialized = serde_json::to_vec_pretty(&config).map_err(|e| e.to_string())?;
    let parent = output
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(std::path::Path::new("."));
    let mut staged = tempfile::NamedTempFile::new_in(parent).map_err(|e| e.to_string())?;
    staged.write_all(&serialized).map_err(|e| e.to_string())?;
    staged.as_file().sync_all().map_err(|e| e.to_string())?;
    if AppConfig::load(staged.path())? != config {
        return Err("Migrated configuration did not round-trip".into());
    }
    staged
        .persist_noclobber(&output)
        .map_err(|e| e.to_string())?;
    println!(
        "Staged version {} at {}; input unchanged; no HID access",
        config.version,
        output.display()
    );
    Ok(())
}
