// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
//! Offline stock-protocol engine. The only constructible endpoint is private process memory.
//! No API accepts a firmware file, HID handle, callback transport or authorization flag.
mod synthetic;
#[cfg(test)]
mod tests;

use super::messages::{control, Phase, BLOCK};
pub use super::plan::Component;
use super::plan::{digest, preflight, Image};
use serde::Serialize;
use std::rc::Rc;
use synthetic::{Fault, MemoryDevice};

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
enum Mode {
    Application,
    KeyboardLoader,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
struct Handle {
    unit: u8,
    generation: u64,
    mode: Mode,
}

/// A capability unique to this one dispatch, including across simultaneous fixture runs.
/// Only the instrumented simulator can witness which dispatch produced stored bytes.
#[derive(Clone, Debug)]
struct Dispatch {
    id: Rc<()>,
    handle: Handle,
}

impl Dispatch {
    fn new(handle: Handle) -> Self {
        Self {
            id: Rc::new(()),
            handle,
        }
    }

    fn consume<T>(&self, evidence: Evidence<T>) -> Result<T, Stop> {
        let origin = evidence.origin.ok_or(Stop::UnknownFreshness)?;
        if origin.handle != self.handle {
            return Err(Stop::HandleChanged);
        }
        if !Rc::ptr_eq(&origin.id, &self.id) {
            return Err(Stop::StaleEvidence);
        }
        Ok(evidence.value)
    }
}

struct Evidence<T> {
    origin: Option<Dispatch>,
    value: T,
}

impl<T> Evidence<T> {
    fn from_dispatch(request: &Dispatch, value: T) -> Self {
        Self {
            origin: Some(request.clone()),
            value,
        }
    }
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Stage {
    Planned,
    Ready,
    TransportComplete,
    LoaderReportedPass,
    ApplicationRecovered,
    VersionConfirmed,
    SyntheticReadbackVerified,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case", tag = "reason", content = "detail")]
pub enum Stop {
    InvalidPlan(&'static str),
    RecoveryRouteUnknown,
    MissingDevice,
    AmbiguousDevice,
    DiscontinuousUnit,
    HandleChanged,
    UnknownFreshness,
    StaleEvidence,
    Interrupted,
    FinalReplyMissing,
    PreparationRejected,
    LoaderRejected,
    ApplicationRecoveryUnknown,
    VersionMismatch,
    ReadbackUnavailable,
    ReadbackMismatch,
}

/// Conservative assessment of the last attempted component in the memory device.
#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum RecoveryAssessment {
    NoTransferStarted,
    ApplicationStateUnknown,
    RunningImageUnverified,
    RunningImageDiffers,
    AllFixtureImagesVerified,
}

#[derive(Debug, Serialize)]
pub struct ComponentJournal {
    pub component: Component,
    pub stages: Vec<Stage>,
    pub blocks_completed: usize,
}

#[derive(Debug, Serialize)]
pub struct EngineReport {
    pub scenario: &'static str,
    pub simulation_only: bool,
    pub live_flashing_allowed: bool,
    pub logical_update_complete: bool,
    pub components: Vec<ComponentJournal>,
    pub stopped: Option<Stop>,
    pub recovery: RecoveryAssessment,
}

fn select(candidates: &[Handle], previous: Handle, mode: Mode) -> Result<Handle, Stop> {
    let candidate = match candidates {
        [] => return Err(Stop::MissingDevice),
        [only] => *only,
        _ => return Err(Stop::AmbiguousDevice),
    };
    if candidate.unit != previous.unit {
        return Err(Stop::DiscontinuousUnit);
    }
    let valid_generation = if mode == previous.mode {
        candidate == previous
    } else {
        candidate.generation > previous.generation
    };
    if candidate.mode != mode || !valid_generation {
        return Err(Stop::HandleChanged);
    }
    Ok(candidate)
}

/// Stronger than the vendor host's single marker check. Unspecified tail bytes are ignored.
fn check_final(component: Component, sent: &[u8], reply: &[u8]) -> Result<(), Stop> {
    let valid = match component {
        Component::Keyboard | Component::Radio => {
            let sum_bytes = if component == Component::Keyboard {
                3
            } else {
                4
            };
            sent.len() == 12
                && sent.starts_with(&[0xba, 0xc2])
                && reply.starts_with(&[0xab, 0xc2])
                && reply.get(2..4) == Some(&sent[2..4])
                && reply.get(4) == Some(&0x55)
                && reply.get(5..5 + sum_bytes) == Some(&sent[4..4 + sum_bytes])
                && (component == Component::Keyboard || reply.get(9..13) == Some(&[0; 4]))
        }
        Component::Led => sent.len() == 5 && sent[0] == 0xc1 && reply.starts_with(&[0xc1, 0x55]),
    };
    valid.then_some(()).ok_or(Stop::LoaderRejected)
}

fn update_component(
    device: &mut MemoryDevice,
    image: &Image,
    application: Handle,
    journal: &mut ComponentJournal,
) -> Result<Handle, Stop> {
    let c = image.component;
    let mode = if c == Component::Keyboard {
        Mode::KeyboardLoader
    } else {
        Mode::Application
    };
    let handle = select(&device.select_route(c), application, mode)?;
    let prepare = control(c, Phase::Prepare, &image.bytes);
    let request = Dispatch::new(handle);
    let reply = request.consume(device.prepare(c, &request, &prepare)?)?;
    // LED's readiness is a synthetic routed-entry witness; 41 has no verified prepare ACK.
    let prepared = match c {
        Component::Led => reply.is_empty(),
        Component::Keyboard | Component::Radio => {
            reply.starts_with(&[0xab, 0xc0]) && reply.get(2..4) == prepare.get(2..4)
        }
    };
    if !prepared {
        return Err(Stop::PreparationRejected);
    }
    journal.stages.push(Stage::Ready);
    for block in image.bytes.chunks(BLOCK) {
        device.data(c, handle, block)?;
        journal.blocks_completed += 1;
    }
    let finalize = control(c, Phase::Finalize, &image.bytes);
    let request = Dispatch::new(handle);
    let receipt = device.finish(c, &request, &finalize)?;
    journal.stages.push(Stage::TransportComplete);
    check_final(
        c,
        &finalize,
        &request.consume(receipt.ok_or(Stop::FinalReplyMissing)?)?,
    )?;
    journal.stages.push(Stage::LoaderReportedPass);

    let request = Dispatch::new(handle);
    let candidates = request.consume(device.recover(c, &request)?)?;
    let application = select(&candidates, handle, Mode::Application)?;
    journal.stages.push(Stage::ApplicationRecovered);
    let request = Dispatch::new(application);
    if request.consume(device.version(c, &request)?)? != image.expected_version {
        return Err(Stop::VersionMismatch);
    }
    journal.stages.push(Stage::VersionConfirmed);
    let request = Dispatch::new(application);
    if digest(request.consume(device.readback(c, &request)?)?) != image.expected_sha256 {
        return Err(Stop::ReadbackMismatch);
    }
    journal.stages.push(Stage::SyntheticReadbackVerified);
    Ok(application)
}

fn run(name: &'static str, mut device: MemoryDevice, images: &[Image]) -> EngineReport {
    let mut report = EngineReport {
        scenario: name,
        simulation_only: true,
        live_flashing_allowed: false,
        logical_update_complete: false,
        components: vec![],
        stopped: None,
        recovery: RecoveryAssessment::NoTransferStarted,
    };
    let result = (|| {
        synthetic::check_manifest(&device.identity, images).map_err(Stop::InvalidPlan)?;
        preflight(&device.identity, images).map_err(Stop::InvalidPlan)?;
        device.check_recovery_route()?;
        let mut application = select(&device.discover(), device.selected(), Mode::Application)?;
        for image in images {
            let mut journal = ComponentJournal {
                component: image.component,
                stages: vec![Stage::Planned],
                blocks_completed: 0,
            };
            let next = update_component(&mut device, image, application, &mut journal);
            report.components.push(journal);
            application = next?;
        }
        Ok(())
    })();
    report.stopped = result.err();
    report.logical_update_complete = result.is_ok();
    report.recovery = match (report.stopped, report.components.last()) {
        (None, _) => RecoveryAssessment::AllFixtureImagesVerified,
        (Some(_), None) => RecoveryAssessment::NoTransferStarted,
        (Some(Stop::ReadbackMismatch), _) => RecoveryAssessment::RunningImageDiffers,
        (_, Some(journal)) if journal.stages.contains(&Stage::ApplicationRecovered) => {
            RecoveryAssessment::RunningImageUnverified
        }
        _ => RecoveryAssessment::ApplicationStateUnknown,
    };
    report
}

/// Execute fixed project-owned packages on independent in-memory devices. No external input.
pub fn simulate_stock_engine() -> Vec<EngineReport> {
    let images = synthetic::package();
    [
        ("complete", Component::Keyboard, Fault::None),
        ("stale-final", Component::Radio, Fault::StaleFinal),
        (
            "application-missing",
            Component::Keyboard,
            Fault::MissingApplication,
        ),
        (
            "same-version-different-image",
            Component::Led,
            Fault::CorruptAfterRestart,
        ),
        ("unknown-readback", Component::Radio, Fault::NoReadback),
    ]
    .into_iter()
    .map(|(name, c, fault)| run(name, MemoryDevice::new(c, fault), &images))
    .collect()
}
