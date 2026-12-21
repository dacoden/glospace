// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
//! Saved definitions and local references are independent of device slots.
//! A hardware macro reference stays opaque until its ownership is known.
use crate::{
    mapping::{Action, Bindings},
    model::AppConfig,
};
use glospace_protocol::macros::Event as WireEvent;
pub use glospace_protocol::macros::{
    wired_ticks, write_extent, Slot, Stream, MAX_DATA, MAX_EVENTS, PAGE,
};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, hash::BuildHasher, io::Read, path::Path};

pub type Library = BTreeMap<MacroId, Sequence>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct MacroId(u64);
impl MacroId {
    // Collision checking is separate. This is a label, never a secret or
    // proof that a similarly labelled slot on another device belongs to us.
    pub fn fresh() -> Self {
        Self(std::collections::hash_map::RandomState::new().hash_one(std::time::SystemTime::now()))
    }
}
impl std::fmt::Display for MacroId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:016x}", self.0)
    }
}
impl From<MacroId> for String {
    fn from(id: MacroId) -> String {
        id.to_string()
    }
}
impl TryFrom<String> for MacroId {
    type Error = &'static str;
    fn try_from(s: String) -> Result<Self, Self::Error> {
        let id = Self(u64::from_str_radix(&s, 16).map_err(|_| "Invalid macro ID")?);
        if id.to_string() != s {
            return Err("Invalid macro ID");
        }
        Ok(id)
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    #[default]
    Once,
    Toggle,
    Held,
}
impl Mode {
    pub const ALL: [Self; 3] = [Self::Once, Self::Toggle, Self::Held];
    pub fn label(self) -> &'static str {
        match self {
            Self::Once => "Once",
            Self::Toggle => "Toggle",
            Self::Held => "While held",
        }
    }
    pub fn code(self) -> u8 {
        match self {
            Self::Once => 0,
            Self::Toggle => 1,
            Self::Held => 2,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Event {
    pub input: Action,
    pub press: bool,
    pub delay_ms: u16,
}
pub fn inputs() -> impl Iterator<Item = (Action, &'static str, &'static str)> {
    Action::choices().filter(|(action, _, _)| code(*action).is_some())
}

fn code(action: Action) -> Option<u8> {
    match action {
        Action::Keyboard { modifier: None, .. } | Action::Mouse { .. } => Some(action.encode()?[2]),
        _ => None,
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sequence {
    pub name: String,
    pub events: Vec<Event>,
}

impl Sequence {
    pub fn duration_ms(&self) -> u64 {
        self.events.iter().map(|e| u64::from(e.delay_ms)).sum()
    }
    pub fn bytes(&self) -> usize {
        4 + self
            .events
            .iter()
            .map(|e| if e.delay_ms <= 127 { 2 } else { 4 })
            .sum::<usize>()
    }
    pub fn encode(&self) -> Result<Stream, String> {
        if self.name.trim().is_empty()
            || self.name.len() > 128
            || self.name.chars().any(char::is_control)
        {
            return Err("Give the macro a name of 1–128 bytes".into());
        }
        if self.events.len() > MAX_EVENTS {
            return Err("Too many events".into());
        }
        let mut events = Vec::with_capacity(self.events.len());
        for e in &self.events {
            events.push(WireEvent {
                code: code(e.input).ok_or("Choose a key or mouse button")?,
                press: e.press,
                delay: e.delay_ms,
            });
        }
        Stream::encode(&events).map_err(str::to_owned)
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Portable {
    format: String,
    version: u8,
    id: MacroId,
    sequence: Sequence,
}
pub fn export(path: &Path, id: MacroId, sequence: &Sequence) -> Result<(), String> {
    sequence.encode()?;
    let file = Portable {
        format: "glospace-macro".into(),
        version: 1,
        id,
        sequence: sequence.clone(),
    };
    crate::presets::export_new(
        path,
        &serde_json::to_string_pretty(&file).map_err(|e| e.to_string())?,
    )
}
pub fn import(path: &Path) -> Result<(MacroId, Sequence), String> {
    let mut json = String::new();
    std::fs::File::open(path)
        .map_err(|e| e.to_string())?
        .take(65537)
        .read_to_string(&mut json)
        .map_err(|e| e.to_string())?;
    if json.len() > 65536 {
        return Err("Macro exceeds 64 KiB".into());
    }
    crate::presets::parse_unique_json(&json).map_err(|e| e.to_string())?;
    let file: Portable = serde_json::from_str(&json).map_err(|e| e.to_string())?;
    if file.format != "glospace-macro" || file.version != 1 {
        return Err("Unsupported macro file".into());
    }
    file.sequence.encode()?;
    Ok((file.id, file.sequence))
}

pub fn references(bindings: &Bindings, id: MacroId) -> usize {
    bindings
        .values()
        .filter(|action| matches!(action,Action::Macro{id:i,..} if *i==id))
        .count()
}
impl AppConfig {
    fn all_bindings(&self) -> impl Iterator<Item = &Bindings> {
        self.devices
            .values()
            .flat_map(|d| &d.profiles)
            .flat_map(|p| &p.layers)
            .map(|l| &l.bindings)
            .chain(self.presets.values().map(|p| &p.bindings))
    }
    pub fn macro_references(&self, id: MacroId) -> usize {
        self.all_bindings().map(|b| references(b, id)).sum()
    }
    pub(crate) fn check_references(&self, bindings: &Bindings) -> Result<(), String> {
        for action in bindings.values() {
            if let Action::Macro { id, .. } = action {
                if !self.macros.contains_key(id) {
                    return Err(format!("Import the referenced macro {id} first"));
                }
            }
        }
        Ok(())
    }
    pub(crate) fn validate_macros(&self) -> Result<(), String> {
        for sequence in self.macros.values() {
            sequence.encode()?;
        }
        for bindings in self.all_bindings() {
            self.check_references(bindings)?;
        }
        Ok(())
    }
    pub fn save_macro(
        &mut self,
        id: MacroId,
        seq: Sequence,
        original: Option<&Sequence>,
    ) -> Result<(), String> {
        seq.encode()?;
        if self.macros.get(&id) != original {
            return Err(
                "Macro ID already exists or has changed. Duplicate to use a new ID.".into(),
            );
        }
        self.macros.insert(id, seq);
        Ok(())
    }
    pub fn delete_macro(&mut self, id: MacroId) -> Result<(), String> {
        if self.macro_references(id) != 0 {
            return Err("Remove this macro from saved assignments and presets first".into());
        }
        self.macros.remove(&id).ok_or("Unknown macro")?;
        Ok(())
    }
}

/// Pure dependency ordering with no default-free slots, no hardware adapter
/// and no inferred reuse. Only offline fixtures can currently establish a
/// pool of explicitly vacant, unreferenced slots. Never edit one in place.
pub mod planning;
#[cfg(test)]
mod tests;
