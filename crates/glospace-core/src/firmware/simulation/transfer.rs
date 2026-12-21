// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
//! Deterministic model of recovered *host-side* transfer loops, not a keyboard.
//!
//! Boundary: unpadded sendMsg/readMsg application payloads, BEFORE the driver's
//! checksum/report-ID/descriptor processing.
//! All responses, failures and completion timing are supplied by the analyst.
//! No I/O, sleep, HID adapter, boot transition, discovery or compatibility bypass.
//! Matching this model is not independent validation against the vendor program.
use super::{digest, Component};
pub use crate::firmware::messages::Phase;
use crate::firmware::messages::{control, BLOCK, MAX_IMAGE};
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum SendFailure {
    Rejected,
    Disconnected,
}

/// Synthetic read completions. None means a completed read with no vector; it
/// does NOT model cancellation of a blocked Windows GetOverlappedResult call.
/// Responses are indexed by attempt, including attempts whose rejected send
/// skips the read. Exhausted lists return None. Send indexes are zero-based globally.
#[derive(Debug, Default)]
pub struct ResponseScript {
    pub prepare: Vec<Option<Vec<u8>>>,
    pub finalize: Vec<Option<Vec<u8>>>,
    pub fail_send: Option<(usize, SendFailure)>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub enum Outcome {
    RejectedInput,
    SendFailed,
    Disconnected,
    PrepareExhausted,
    FinalRejected,
    VendorBoundsFailure,
    /// Only the recovered host marker test passed against a synthetic response.
    HostMarkerAccepted,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub enum Event {
    Send {
        phase: Phase,
        bytes: usize,
        checksum_enum: u8,
        failure: Option<SendFailure>,
    },
    Read {
        phase: Phase,
        response: Option<Vec<u8>>,
    },
    KnownDelayMs(u64),
    /// Caller-specific duration is unresolved; no value is invented here.
    UnknownBlockDelay,
    LedProgressEndpoint,
}

#[derive(Debug, Serialize)]
pub struct TransferReport {
    pub component: Component,
    pub outcome: Outcome,
    pub events: Vec<Event>,
    pub simulation_only: bool,
    pub responses_are_synthetic: bool,
    pub image_digest_matches: bool,
    pub installation_verified: bool,
    pub compatibility_verified: bool,
    pub authenticity_verified: bool,
    pub live_flashing_allowed: bool,
    pub limitation: &'static str,
}

/// Intentionally concrete, private and memory-only: cannot be supplied with a
/// production transport. A send return value and a read response are independent.
struct MemoryTransport<'a> {
    script: &'a ResponseScript,
    send_index: usize,
    report: TransferReport,
}

impl MemoryTransport<'_> {
    fn send(&mut self, phase: Phase, payload: &[u8], checksum_enum: u8) -> Option<SendFailure> {
        let failure = self
            .script
            .fail_send
            .and_then(|(index, failure)| (index == self.send_index).then_some(failure));
        self.send_index += 1;
        self.report.events.push(Event::Send {
            phase,
            bytes: payload.len(),
            checksum_enum,
            failure,
        });
        failure
    }

    fn read(&mut self, phase: Phase, attempt: usize) -> Option<Vec<u8>> {
        let responses = match phase {
            Phase::Prepare => &self.script.prepare,
            Phase::Finalize => &self.script.finalize,
            Phase::Data => unreachable!("No per-block reads in recovered fragments"),
        };
        let response = responses.get(attempt).cloned().flatten();
        self.report.events.push(Event::Read {
            phase,
            response: response.clone(),
        });
        response
    }

    fn delay(&mut self, millis: u64) {
        self.report.events.push(Event::KnownDelayMs(millis));
    }
}

fn failure_outcome(failure: SendFailure) -> Outcome {
    match failure {
        SendFailure::Rejected => Outcome::SendFailed,
        SendFailure::Disconnected => Outcome::Disconnected,
    }
}

fn drive(transport: &mut MemoryTransport<'_>, component: Component, image: &[u8]) -> Outcome {
    let led = component == Component::Led;
    let checksum = if led { 0 } else { 2 };
    let prepare = control(component, Phase::Prepare, image);
    if led {
        transport.delay(100);
        // Deliberately preserve the observed host weakness, not a safe policy:
        // this fragment ignores the preparation send result.
        transport.send(Phase::Prepare, &prepare, checksum);
        transport.delay(100);
    } else {
        let mut ready = false;
        for attempt in 0..10 {
            match transport.send(Phase::Prepare, &prepare, checksum) {
                None => {
                    transport.delay(10);
                    ready = transport.read(Phase::Prepare, attempt).is_some();
                }
                // 0x861f8a → 0x8620c0 returns an absent vector without a read.
                Some(SendFailure::Rejected) => {}
                // Our explicit disconnect fixture ends the handle generation.
                Some(SendFailure::Disconnected) => return Outcome::Disconnected,
            }
            transport.delay(1000); // Includes successful attempt in the binary.
            if ready {
                break;
            }
        }
        if !ready {
            return Outcome::PrepareExhausted;
        }
    }
    for block in image.chunks(BLOCK) {
        // Method selector at 0x8c4d28: wired ISO MLED requests 10 ms,
        // KEYBOARD8K and KEYBOARD8KRF request 5 ms. No device ACK is implied.
        transport.delay(if led { 10 } else { 5 });
        if let Some(failure) = transport.send(Phase::Data, block, 2) {
            return failure_outcome(failure);
        }
    }
    let finalize = control(component, Phase::Finalize, image);
    if !led {
        transport.delay(10);
    }
    let mut outcome = Outcome::FinalRejected;
    for attempt in 0..if led { 5 } else { 1 } {
        if led {
            transport.delay(500);
        }
        if let Some(failure) = transport.send(Phase::Finalize, &finalize, checksum) {
            return failure_outcome(failure);
        }
        transport.delay(100);
        if let Some(response) = transport.read(Phase::Finalize, attempt) {
            let offset = if led { 1 } else { 4 };
            let Some(&marker) = response.get(offset) else {
                return Outcome::VendorBoundsFailure; // Report the path; never panic.
            };
            if marker == 0x55 {
                outcome = Outcome::HostMarkerAccepted;
                break;
            }
        }
    }
    if led {
        transport.report.events.push(Event::LedProgressEndpoint);
    }
    outcome
}

/// Run the recovered transfer fragment only. Caller supplies an application
/// slice, never a container or filename-derived offset. Digest equality guards
/// accidental fixture changes; a caller-supplied hash does not authenticate it.
/// Rejects oversized scripts/images before any modeled operation. No descriptors,
/// board identity, erase/write semantics or post-update version are fabricated.
pub fn simulate_transfer_fragment(
    component: Component,
    image: &[u8],
    expected_sha256: &str,
    script: &ResponseScript,
) -> TransferReport {
    let mut transport = MemoryTransport {
        script,
        send_index: 0,
        report: TransferReport {
            component,
            outcome: Outcome::RejectedInput,
            events: Vec::new(),
            simulation_only: true,
            responses_are_synthetic: true,
            image_digest_matches: false,
            installation_verified: false,
            compatibility_verified: false,
            authenticity_verified: false,
            live_flashing_allowed: false,
            limitation: "RPC-boundary simulation. A rejected KB/RF preparation send consumes one attempt. An explicit mock disconnect ends the session. Discovery, Windows I/O timing and installation verification are outside this model.",
        },
    };
    if image.is_empty()
        || image.len() > MAX_IMAGE
        || script.prepare.len() > if component == Component::Led { 0 } else { 10 }
        || script.finalize.len() > if component == Component::Led { 5 } else { 1 }
        || script
            .prepare
            .iter()
            .chain(&script.finalize)
            .flatten()
            .any(|r| r.len() > 64)
        || script.fail_send.is_some_and(|(index, _)| {
            index >= image.len().div_ceil(BLOCK) + if component == Component::Led { 6 } else { 11 }
        })
        || digest(image) != expected_sha256
    {
        return transport.report;
    }
    transport.report.image_digest_matches = true;
    transport.report.outcome = drive(&mut transport, component, image);
    transport.report
}

#[derive(Debug, Serialize)]
pub struct ScenarioReport {
    pub scenario: &'static str,
    #[serde(flatten)]
    pub report: TransferReport,
}

/// Fixed public CLI fixtures, containing no proprietary image bytes or identities.
pub fn simulate_transfer_scenarios() -> Vec<ScenarioReport> {
    let image: Vec<u8> = (0..65).collect();
    let hash = digest(&image);
    let mut reports = Vec::new();
    for component in [Component::Keyboard, Component::Radio, Component::Led] {
        for scenario in [
            "success-marker",
            "missing-final",
            "negative-final",
            "short-final",
            "block-rejected",
            "disconnected",
            "prepare-send-rejected",
        ] {
            let led = component == Component::Led;
            let mut script = ResponseScript {
                prepare: if led { vec![] } else { vec![Some(vec![])] },
                finalize: vec![Some(if led {
                    vec![0, 0x55]
                } else {
                    vec![0, 0, 0, 0, 0x55]
                })],
                fail_send: None,
            };
            match scenario {
                "missing-final" => script.finalize.clear(),
                "negative-final" => script.finalize = vec![Some(vec![0; 5])],
                "short-final" => script.finalize = vec![Some(vec![])],
                "block-rejected" => script.fail_send = Some((1, SendFailure::Rejected)),
                "disconnected" => script.fail_send = Some((2, SendFailure::Disconnected)),
                "prepare-send-rejected" => script.fail_send = Some((0, SendFailure::Rejected)),
                _ => {}
            }
            reports.push(ScenarioReport {
                scenario,
                report: simulate_transfer_fragment(component, &image, &hash, &script),
            });
        }
    }
    reports
}

#[cfg(test)]
mod tests;
