// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
//! A way out of a stop left by one shared Solid.
//!
//! Such a stop exists because a save may still be pending in the keyboard's
//! working memory. That memory needs power, and this model is powered only by
//! its cable. So the cable has to come out. That this clears a pending save is
//! an inference. Elapsed time, a restart of the computer or a new connection
//! alone never release a stop, and nothing is sent again. A release says
//! nothing about what was stored.
//!
//! 1. [`watch`]: the recorded keyboard stays connected for thirty seconds, then
//!    leaves its USB port for ten and returns there as a new connection. Any
//!    early removal, gap in watching or other change starts this again.
//! 2. A person confirms what the host cannot see: that this is the affected
//!    keyboard, that its lights went out and that it works normally.
//! 3. The host listens for unexpected activity, then reads the active profile
//!    and the firmware labels. An invalid profile keeps the stop.
//! 4. The stopped record is kept under a new name before access is released.
use crate::{
    solid::SaveWindow, supervised::PassiveReport, transaction::Journal, transport::GmmkDevice,
    FirmwareVersions, SupportedDevice, VersionEvidence,
};
use hidapi::HidApi;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const PAUSED: &str = "Access stays paused.";

mod watch;
use watch::{clock, connected, usb_devices, Endpoint, PowerCycle, Seen, UsbDevice, View};

/// Facts written beside the kept record. Only this module creates it.
pub struct Evidence(pub(crate) serde_json::Value);

#[cfg(test)]
impl Evidence {
    pub(crate) fn fixture() -> Self {
        Self(serde_json::json!({ "fixture": true }))
    }
}

/// What the person has to do next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Nothing counts until the recorded keyboard is connected.
    Connect,
    /// The list of USB devices cannot be read. Nothing counts.
    CannotWatch,
    /// A save may still be running. Cutting power now could lose settings.
    LeaveConnected(Duration),
    Unplug,
    KeepUnplugged(Duration),
    PlugIn,
    /// It is back at its port, but not ready yet.
    Starting,
    Returned,
}

/// Why the steps began again with the full wait.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Restart {
    /// Disconnected before the wait was over.
    TooEarly,
    /// Connected again before the absence was long enough.
    TooSoon,
    /// Too long between two looks, for example during suspend.
    NotWatched,
    /// Another connection appeared without a watched absence.
    Changed,
    /// The hub went away as well, so the keyboard's absence proves nothing.
    PortLost,
    /// Another device was in the keyboard's socket.
    PortTaken,
}

/// The reason stays until the wait has been completed again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Progress {
    pub step: Step,
    pub restarted: Option<Restart>,
}

/// Exclusive access to one recoverable stop. Dropping it changes nothing.
pub struct StoppedKeyboard {
    journal: Journal,
}

/// Seen to leave and return. Still stopped.
pub struct Reconnected {
    journal: Journal,
    seen: Seen,
}

/// What only a person can tell. All are needed. This model has no serial number
/// that GloSpace could rely on, so a replacement at the same port is
/// indistinguishable to the host.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Health {
    pub same_keyboard: bool,
    pub lights_went_out: bool,
    pub works_normally: bool,
}

impl Health {
    fn check(self) -> Result<(), String> {
        Err(if !self.same_keyboard {
            "Recovery needs the keyboard of the unclear change. Access stays paused."
        } else if !self.lights_went_out {
            "The keyboard may not have lost power. Start again and unplug its cable completely. Access stays paused."
        } else if !self.works_normally {
            "Access stays paused. If the keyboard does not work normally, contact Glorious support."
        } else {
            return Ok(());
        }
        .into())
    }
}

/// All interfaces of this model that are ready. This can take long, because the
/// system also reads names from the keyboard's USB entry. So it is never part
/// of a timed look.
fn interfaces(api: &mut HidApi) -> Vec<Endpoint> {
    if api.refresh_devices().is_err() {
        return vec![];
    }
    let with_connection = |device: SupportedDevice| {
        let generation = crate::transport::connection_instance(&device.path).ok()?;
        Some(Endpoint { device, generation })
    };
    let ready = GmmkDevice::supported_devices(api);
    ready.into_iter().filter_map(with_connection).collect()
}

/// The one of them that belongs to the connected keyboard and is still the same
/// connection. `None` never means that the keyboard is absent.
fn endpoint(found: &[Endpoint], devices: &[UsbDevice]) -> Option<Endpoint> {
    let node = connected(devices).ok()??.keyboard.node;
    let mut current = found.iter().filter(|e| {
        crate::transport::usb_parent(&e.device.path).as_ref() == Some(&node)
            && crate::transport::connection_instance(&e.device.path)
                .ok()
                .as_ref()
                == Some(&e.generation)
    });
    current.next().filter(|_| current.next().is_none()).cloned()
}

impl StoppedKeyboard {
    pub fn lease() -> Result<Self, String> {
        crate::require_shared_solid()?;
        Ok(Self {
            journal: Journal::open_stopped().map_err(|e| e.to_string())?,
        })
    }

    /// Reads lists of devices only. Waits for the person, never for a time
    /// after which the stop would expire.
    pub fn await_power_removal(
        self,
        cancelled: &AtomicBool,
        progress: &mut dyn FnMut(Progress),
    ) -> Result<Reconnected, String> {
        let mut api = HidApi::new().map_err(|e| e.to_string())?;
        let mut cycle = PowerCycle::new(self.journal.recorded().map_err(|e| e.to_string())?);
        // Known before the first look, so that a connected keyboard is not asked for.
        let mut found = interfaces(&mut api);
        loop {
            if cancelled.load(Ordering::Relaxed) {
                return Err("Recovery cancelled. Access stays paused.".into());
            }
            let began = clock()?;
            let now = match usb_devices(Path::new(watch::USB_DEVICES)) {
                Ok(devices) => {
                    let endpoint = endpoint(&found, &devices);
                    let ended = clock()?;
                    let missing = endpoint.is_none() && devices.iter().any(|d| d.model);
                    let now = cycle.advance(&View {
                        began,
                        ended,
                        devices,
                        endpoint,
                    })?;
                    if missing && cycle.needs_interface() {
                        found = interfaces(&mut api);
                    }
                    now
                }
                Err(_) => cycle.unobserved(clock()?),
            };
            progress(now);
            if let Some(seen) = cycle.returned() {
                return Ok(Reconnected {
                    journal: self.journal,
                    seen,
                });
            }
            std::thread::sleep(Duration::from_millis(250));
        }
    }
}

/// The connection that was seen to return, and no other.
fn check_link(seen: &Seen) -> Result<(), String> {
    let devices = usb_devices(Path::new(watch::USB_DEVICES))
        .map_err(|e| format!("The connection could not be confirmed ({e}). {PAUSED}"))?;
    if connected(&devices)?.as_ref() != Some(&seen.link) {
        return Err(format!(
            "The keyboard was reconnected again. Start again. {PAUSED}"
        ));
    }
    Ok(())
}

impl Reconnected {
    /// Four queries at most, after a quiet interval. No change is sent.
    pub fn finish(self, health: Health) -> Result<(), String> {
        health.check()?;
        let Self { journal, seen } = self;
        let paused = |e: crate::GmmkError| format!("{e}. {PAUSED}");
        check_link(&seen)?;
        let api = HidApi::new().map_err(|e| format!("{e}. {PAUSED}"))?;
        let Endpoint { device, generation } = &seen.endpoint;
        if GmmkDevice::supported_devices(&api) != [device.clone()] {
            return Err(format!("The keyboard is not ready. Start again. {PAUSED}"));
        }
        // Compares the connection before and after opening.
        let handle =
            GmmkDevice::open_stopped(&api, device, generation.clone(), journal).map_err(paused)?;
        let found = inspect(&handle)?;
        handle.check_connection().map_err(paused)?;
        check_link(&seen)?;
        // Says itself what the disk holds if saving fails.
        handle
            .journal
            .release(found.evidence(&seen))
            .map_err(|e| e.to_string())
    }
}

trait Probe {
    fn passive(&self) -> Result<(Instant, Option<PassiveReport>), String>;
    fn pair(&self) -> Result<(u8, u8), String>;
    fn versions(&self) -> Result<(FirmwareVersions, VersionEvidence), String>;
}

impl Probe for GmmkDevice {
    fn passive(&self) -> Result<(Instant, Option<PassiveReport>), String> {
        let input = self
            .visualization_device
            .as_ref()
            .ok_or("Cannot listen to the keyboard")?;
        let mut raw = [0; 256];
        let n = input
            .read_timeout(&mut raw, 10)
            .map_err(|e| e.to_string())?;
        let report = (n > 0).then(|| PassiveReport::classify(&raw[..n]));
        Ok((Instant::now(), report))
    }

    fn pair(&self) -> Result<(u8, u8), String> {
        let response = self.get_profile().map_err(|e| e.to_string())?;
        if response.len() != 65 {
            return Err("Incomplete profile response".into());
        }
        Self::parse_profile_response(&response).map_err(|e| e.to_string())
    }

    fn versions(&self) -> Result<(FirmwareVersions, VersionEvidence), String> {
        let versions = self.get_firmware_versions().map_err(|e| e.to_string())?;
        let evidence = self.version_evidence().map_err(|e| e.to_string())?;
        Ok((versions, evidence))
    }
}

struct Found {
    pair: (u8, u8),
    versions: FirmwareVersions,
}

impl Found {
    fn evidence(&self, seen: &Seen) -> Evidence {
        let v = self.versions;
        Evidence(serde_json::json!({
            "released_unix": std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |t| t.as_secs()),
            "host_saw": "the recorded keyboard's USB port lost it and got it back as a new connection",
            "undisturbed_seconds_before": PowerCycle::UNDISTURBED.as_secs(),
            "absent_seconds": seen.absent.as_secs(),
            "longest_unwatched_milliseconds": PowerCycle::MAX_GAP.as_millis() as u64,
            "usb_number_before_and_after": [seen.previous_number, seen.link.keyboard.number],
            "same_connection_as_the_change_at_start": seen.same_connection_at_start,
            "person_confirmed": ["same keyboard", "lights went out", "works normally"],
            "power_loss": "inferred, not measured",
            "quiet_seconds": SaveWindow::AFTER.as_secs(),
            "active_pair_zero_based": [self.pair.0, self.pair.1],
            "labels": format!("KBv{:x} RFv{:x} LEDv{:x}", v.keyboard, v.radio, v.led),
            "stored_settings": "not verified",
        }))
    }
}

fn inspect(probe: &impl Probe) -> Result<Found, String> {
    let (began, mut report) = probe.passive()?;
    let mut now = began;
    // Typing is expected. A marker or selection means the keyboard is busy.
    while report.is_some() || now.saturating_duration_since(began) < SaveWindow::AFTER {
        if !matches!(report, None | Some(PassiveReport::OtherReport(_))) {
            return Err("The keyboard is still busy. Access stays paused. Start again.".into());
        }
        (now, report) = probe.passive()?;
    }
    let pair = probe.pair().map_err(|e| {
        format!("The active profile could not be confirmed ({e}). Access stays paused.")
    })?;
    let (versions, evidence) = probe.versions()?;
    if evidence != VersionEvidence::SupportPackageMatch {
        return Err(
            "The keyboard does not report the expected firmware versions. Access stays paused."
                .into(),
        );
    }
    Ok(Found { pair, versions })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    const fn s(n: u64) -> Duration {
        Duration::from_secs(n)
    }

    #[test]
    fn a_build_without_solid_offers_no_recovery() {
        if !crate::shared_solid_enabled() {
            let refused = StoppedKeyboard::lease().err();
            assert_eq!(refused.as_deref(), Some(crate::OBSERVATION_ONLY));
        }
    }

    #[test]
    fn every_answer_is_needed() {
        for n in 0..8 {
            let health = Health {
                same_keyboard: n & 1 > 0,
                lights_went_out: n & 2 > 0,
                works_normally: n & 4 > 0,
            };
            let result = health.check();
            assert_eq!(result.is_ok(), n == 7);
            assert!(result.err().is_none_or(|e| e.contains(PAUSED)));
        }
    }

    struct Script {
        t: Instant,
        input: RefCell<Vec<(u64, Option<PassiveReport>)>>,
        pair: Result<(u8, u8), String>,
        evidence: VersionEvidence,
        queries: RefCell<Vec<&'static str>>,
    }

    impl Probe for Script {
        fn passive(&self) -> Result<(Instant, Option<PassiveReport>), String> {
            assert!(self.queries.borrow().is_empty());
            let mut input = self.input.borrow_mut();
            if input.is_empty() {
                return Err("Input lost".into());
            }
            let (n, report) = input.remove(0);
            Ok((self.t + s(n), report))
        }
        fn pair(&self) -> Result<(u8, u8), String> {
            self.queries.borrow_mut().push("pair");
            self.pair.clone()
        }
        fn versions(&self) -> Result<(FirmwareVersions, VersionEvidence), String> {
            self.queries.borrow_mut().push("versions");
            let versions = FirmwareVersions {
                keyboard: 0x103,
                radio: 0x200,
                led: 0x101,
            };
            Ok((versions, self.evidence))
        }
    }

    #[test]
    fn inspection_listens_first_and_keeps_the_stop_on_any_doubt() {
        use PassiveReport::*;
        use VersionEvidence::*;
        let quiet = vec![(0, None), (5, Some(OtherReport(Some(1)))), (10, None)];
        let with = |r| vec![(0, None), (5, Some(r)), (10, None)];
        let bad = || Err("Invalid profile 12".to_owned());
        for (input, pair, evidence, queries) in [
            (quiet.clone(), Ok((0, 2)), SupportPackageMatch, 2),
            (with(StatusStart), Ok((0, 0)), SupportPackageMatch, 0),
            (with(StatusEnd), Ok((0, 0)), SupportPackageMatch, 0),
            (with(Profile(0, 1)), Ok((0, 0)), SupportPackageMatch, 0),
            (vec![(0, None)], Ok((0, 0)), SupportPackageMatch, 0),
            (quiet.clone(), bad(), SupportPackageMatch, 1),
            (quiet.clone(), Ok((0, 0)), Incomplete, 2),
            (quiet, Ok((0, 0)), Earlier, 2),
        ] {
            let accepted = queries == 2 && evidence == SupportPackageMatch;
            let script = Script {
                t: Instant::now(),
                input: RefCell::new(input),
                pair,
                evidence,
                queries: Default::default(),
            };
            let found = inspect(&script);
            assert_eq!(found.is_ok(), accepted);
            assert_eq!(script.queries.borrow().len(), queries);
            if let Ok(found) = found {
                let kept = found.evidence(&watch::tests::seen()).0;
                assert_eq!(kept["power_loss"], "inferred, not measured");
                assert_eq!(
                    kept["usb_number_before_and_after"],
                    serde_json::json!([7, 8])
                );
                assert_eq!(kept["labels"], "KBv103 RFv200 LEDv101");
                assert_eq!(kept["stored_settings"], "not verified");
            }
        }
    }
}
