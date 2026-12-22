// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
//! One shared Solid from a quiet start to a settled save. Grants nothing: the
//! distribution policy, the journal and the caller's approval stay separate.
use super::{SaveDecision, SaveWindow};
use crate::{supervised::PassiveReport, transaction::Journal, GmmkDevice};
use std::sync::mpsc::{Receiver, Sender};
use std::time::{Duration, Instant};

/// What the host saw and when. Times come from the monotonic clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SolidStep {
    /// Listening on the checked pair. Nothing has been sent.
    Listening { at: Instant },
    /// Quiet so far. Slow final checks belong here. An error sends nothing.
    Ready { at: Instant },
    /// Last step before the report. Return at once. An error sends nothing,
    /// any later failure counts as possibly sent.
    Sending { at: Instant },
    /// Around the single host transfer. Not evidence of any processing.
    Submitted { began: Instant, returned: Instant },
    /// Receipt by the host, never the time inside the keyboard.
    Report {
        at: Instant,
        length: usize,
        kind: PassiveReport,
    },
    /// One start, one end and the full quiet interval. An error here keeps the stop.
    Quiet { at: Instant },
}

/// `None` is an empty passive read that ended at this time.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Receipt {
    pub at: Instant,
    pub length: usize,
    pub report: Option<PassiveReport>,
}

pub(crate) trait Link {
    fn selector(&self) -> Result<Vec<u8>, String>;
    fn restrict(&self) -> Result<(), String>;
    /// The single report, returning the times just before and after the transfer.
    fn send(&self) -> Result<(Instant, Instant), String>;
}

/// Stamps reports on arrival, also while the single report is being sent.
/// Ends with the receiving side or on the first read error.
pub(crate) fn listen(input: &hidapi::HidDevice, out: &Sender<Result<Receipt, String>>) {
    let mut raw = [0; 256];
    loop {
        let read = input.read_timeout(&mut raw, 10);
        let at = Instant::now();
        let receipt = read.map_err(|e| e.to_string()).map(|length| Receipt {
            at,
            length,
            report: (length > 0).then(|| PassiveReport::classify(&raw[..length])),
        });
        let failed = receipt.is_err();
        if out.send(receipt).is_err() || failed {
            return;
        }
    }
}

/// Runs inside one admitted submission. After the report nothing else is sent.
pub(crate) fn settle_one(
    journal: &Journal,
    link: &impl Link,
    pair: (u8, u8),
    quiet: Duration,
    input: &Receiver<Result<Receipt, String>>,
    observe: &mut dyn FnMut(SolidStep) -> Result<(), String>,
) -> Result<(), String> {
    let response = link.selector()?;
    if response.len() != 65 || GmmkDevice::parse_profile_response(&response).ok() != Some(pair) {
        return Err("Active profile and layer differ from the request".into());
    }
    link.restrict()?;
    journal.require_settling();
    let next = |observe: &mut dyn FnMut(SolidStep) -> Result<(), String>| {
        let r = input
            .recv_timeout(Duration::from_secs(5))
            .map_err(|_| "Passive reader stopped")??;
        if let Some(kind) = r.report {
            let (at, length) = (r.at, r.length);
            observe(SolidStep::Report { at, length, kind })?;
        }
        Ok((r.at, r.report))
    };
    // After the pair check, so a switch in between ends the attempt.
    let at = Instant::now();
    observe(SolidStep::Listening { at })?;
    let mut window = SaveWindow::open(at, quiet);
    if window.run(|| next(observe))? != SaveDecision::Submit {
        return Err("No quiet interval before submission".into());
    }
    observe(SolidStep::Ready { at: Instant::now() })?;
    // The observer may have taken a moment. Look once more before sending.
    for receipt in input.try_iter() {
        let r = receipt?;
        if let Some(kind) = r.report {
            let (at, length) = (r.at, r.length);
            observe(SolidStep::Report { at, length, kind })?;
            return Err("Keyboard activity before submission".into());
        }
    }
    observe(SolidStep::Sending { at: Instant::now() })?;
    let (began, returned) = link.send()?;
    window.submitted(began, returned);
    observe(SolidStep::Submitted { began, returned })?;
    match window.run(|| next(observe))? {
        SaveDecision::Settled(settled) => {
            observe(SolidStep::Quiet { at: Instant::now() })?;
            journal.settle(settled);
            Ok(())
        }
        _ => Err("Save not seen to settle".into()),
    }
}
