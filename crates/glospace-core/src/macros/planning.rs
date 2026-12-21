// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::{mapping::MappingPlan, model::KeyboardLayout};
use glospace_protocol::mapping::Position;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, PartialEq, Eq)]
pub enum Step {
    Page(Slot, u8),
    Verify(Slot),
    Reference(Position, [u8; 4]),
}

/// A hypothetical dependency graph, never a list of HardwareOperations.
/// The caller must supply confirmed vacancies, excluding all unknowns,
/// existing owners, pending uploads and observed references.
#[derive(Debug)]
pub struct Plan {
    streams: BTreeMap<Slot, Stream>,
    pub slots: BTreeMap<MacroId, Slot>,
    steps: Vec<Step>,
}
impl Plan {
    pub fn new(
        library: &Library,
        contexts: &[(u8, u8, &Bindings)],
        mut vacant: BTreeSet<Slot>,
    ) -> Result<Self, String> {
        let mut seen = BTreeSet::new();
        let mut streams = BTreeMap::new();
        let mut slots = BTreeMap::new();
        let mut steps = Vec::new();
        let mut refs = Vec::new();
        for &(profile, layer, bindings) in contexts {
            if !seen.insert((profile, layer)) {
                return Err("Duplicate mapping context".into());
            }
            let mapping = MappingPlan::new(KeyboardLayout::Iso, bindings, profile, layer)?;
            for change in mapping.changes {
                let Action::Macro { id, mode } = change.action else {
                    continue;
                };
                let slot = if let Some(&slot) = slots.get(&id) {
                    slot
                } else {
                    let stream = library.get(&id).ok_or("Unknown macro")?.encode()?;
                    let slot = vacant.pop_first().ok_or("No confirmed vacant macro slot")?;
                    for page in slot.pages(&stream) {
                        steps.push(Step::Page(slot, page[2]));
                    }
                    steps.push(Step::Verify(slot));
                    slots.insert(id, slot);
                    streams.insert(slot, stream);
                    slot
                };
                refs.push(Step::Reference(
                    change.position,
                    slot.reference(mode.code()).ok_or("Invalid mode")?,
                ));
            }
        }
        steps.extend(refs);
        Ok(Self {
            streams,
            slots,
            steps,
        })
    }

    /// Offline observations only. A sent page is not verified content.
    /// No retry, rollback or reuse of any touched slot after a failure.
    pub fn assess(&self, observations: &[Outcome<'_>]) -> Result<Progress, String> {
        if observations.len() > self.steps.len() {
            return Err("Unexpected extra outcome".into());
        }
        let mut progress = Progress::default();
        for (step, outcome) in self.steps.iter().zip(observations) {
            match step {
                Step::Page(slot, _) => {
                    progress.touched.insert(*slot);
                }
                Step::Verify(_) | Step::Reference(..) => {}
            }
            if *outcome == Outcome::Failed {
                progress.failed = true;
                return Ok(progress);
            }
            match (step, outcome) {
                (Step::Page(slot, page), Outcome::PageSent(s, p)) if slot == s && page == p => {
                    progress.sent_pages += 1
                }
                (Step::Verify(slot), Outcome::Record(s, raw)) if slot == s => {
                    if !self.streams[slot].matches_record(raw) {
                        progress.failed = true;
                        return Ok(progress);
                    }
                    progress.verified.insert(*slot);
                }
                (Step::Reference(key, expected), Outcome::ReferenceSent(k, sent))
                    if key == k && expected == sent =>
                {
                    progress.sent_references += 1
                }
                _ => return Err("Out-of-order or unverified macro dependency".into()),
            }
        }
        progress.complete = observations.len() == self.steps.len() && !self.steps.is_empty();
        Ok(progress)
    }
    pub fn steps(&self) -> &[Step] {
        &self.steps
    }
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Outcome<'a> {
    PageSent(Slot, u8),
    Record(Slot, &'a [u8; glospace_protocol::macros::STRIDE]),
    ReferenceSent(Position, [u8; 4]),
    Failed,
}
#[derive(Default, Debug)]
pub struct Progress {
    pub touched: BTreeSet<Slot>,
    /// Only the defined stream and terminator matched. No tail or ownership proof.
    pub verified: BTreeSet<Slot>,
    pub sent_pages: usize,
    pub sent_references: usize,
    pub failed: bool,
    /// End of the submission sequence. References are not read back here.
    pub complete: bool,
}
