// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
//! Watches one known keyboard leave its USB port and return there as a new
//! connection. Reads what the kernel already knows. Nothing here opens the
//! keyboard or causes USB traffic.
//!
//! This is repeated sampling, not continuous observation. Something shorter
//! than the time between two samples can go unseen, and the host cannot see
//! power at all.
use super::{Progress, Restart, Step};
use crate::{solid::SaveWindow, transaction::Recorded, SupportedDevice, PRODUCT_ID, VENDOR_ID};
use std::path::{Path, PathBuf};
use std::time::Duration;
use std::{fs, io};

pub(super) const USB_DEVICES: &str = "/sys/bus/usb/devices";

const AMBIGUOUS: &str =
    "More than one keyboard of this model is connected. Connect only the affected one and start again. Access stays paused.";
const OTHER_KEYBOARD: &str =
    "This is not the USB port or keyboard of the unclear change. Use the same USB port and start again. Access stays paused.";
const NOT_NEW: &str =
    "The keyboard did not return as a new connection. Start again. Access stays paused.";

/// Seconds since boot, counting suspend. A paused process sees it move on too.
pub(super) fn clock() -> Result<Duration, String> {
    let text = fs::read_to_string("/proc/uptime").map_err(|e| e.to_string())?;
    parse_uptime(&text).ok_or_else(|| "Cannot read the system clock".into())
}

fn parse_uptime(text: &str) -> Option<Duration> {
    let seconds = text.split_whitespace().next()?.parse().ok()?;
    Duration::try_from_secs_f64(seconds).ok()
}

#[derive(Clone, Debug)]
pub(super) struct UsbDevice {
    /// Resolved location, which names the whole chain of hubs and ports.
    pub node: PathBuf,
    /// Assigned by the kernel at each enumeration.
    pub number: u32,
    pub model: bool,
    /// Where a faster device in the same socket would appear. Only for a
    /// keyboard, and only if the kernel knows that the ports share a socket.
    pub twin: Option<PathBuf>,
}

/// The twin is only a hint about the socket. It can change by itself, for
/// example with the other half of a hub, and is never part of a connection.
impl PartialEq for UsbDevice {
    fn eq(&self, other: &Self) -> bool {
        (&self.node, self.number, self.model) == (&other.node, other.number, other.model)
    }
}
impl Eq for UsbDevice {}

/// All USB devices or an error. An unreadable, empty or incomplete list is
/// never an answer, because it would look like an unplugged keyboard.
pub(super) fn usb_devices(root: &Path) -> io::Result<Vec<UsbDevice>> {
    let invalid = |what| io::Error::new(io::ErrorKind::InvalidData, what);
    let mut devices = Vec::new();
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        if entry.file_name().to_string_lossy().contains(':') {
            continue; // an interface of a device
        }
        let node = entry.path().canonicalize()?;
        let read = |name| fs::read_to_string(node.join(name)).map(|s| s.trim().to_owned());
        let id = |name| {
            u16::from_str_radix(&read(name)?, 16).map_err(|_| invalid("Unreadable USB identity"))
        };
        let model = (id("idVendor")?, id("idProduct")?) == (VENDOR_ID, PRODUCT_ID);
        devices.push(UsbDevice {
            model,
            twin: model.then(|| twin(&node)).flatten(),
            number: read("devnum")?
                .parse()
                .map_err(|_| invalid("Unreadable USB number"))?,
            node,
        });
    }
    // Every computer that had the keyboard connected has at least one hub.
    let complete = |d: &UsbDevice| !d.model || hub(&devices, d).is_some();
    if devices.is_empty() || !devices.iter().all(complete) {
        return Err(invalid("Incomplete list of USB devices"));
    }
    Ok(devices)
}

/// A USB 3 socket has two ports, and the kernel links them as peers. A port
/// `usb3-port6` holds the device `3-6`, a port `3-1-port4` holds `3-1.4`.
fn twin(node: &Path) -> Option<PathBuf> {
    let name = node.file_name()?.to_str()?;
    let hub = node.parent()?;
    let port = format!(
        "{}-port{}",
        hub.file_name()?.to_str()?,
        name.rsplit(['-', '.']).next()?
    );
    let peer = fs::read_dir(hub).ok()?.flatten().find_map(|interface| {
        interface
            .path()
            .join(&port)
            .join("peer")
            .canonicalize()
            .ok()
    })?;
    let (hub, port) = peer.file_name()?.to_str()?.rsplit_once("-port")?;
    let child = match hub.strip_prefix("usb") {
        Some(bus) => format!("{bus}-{port}"),
        None => format!("{hub}.{port}"),
    };
    Some(peer.parent()?.parent()?.join(child))
}

fn hub<'a>(devices: &'a [UsbDevice], device: &UsbDevice) -> Option<&'a UsbDevice> {
    let parent = device.node.parent()?;
    devices.iter().find(|d| d.node == parent)
}

/// One keyboard at one port, together with the hub that reports that port.
#[derive(Clone, Debug)]
pub(super) struct Link {
    pub keyboard: UsbDevice,
    hub: UsbDevice,
    twin: Option<PathBuf>,
}

impl PartialEq for Link {
    fn eq(&self, other: &Self) -> bool {
        (&self.keyboard, &self.hub) == (&other.keyboard, &other.hub)
    }
}
impl Eq for Link {}

impl Link {
    /// Something else is in the socket, so nothing shows an empty port.
    fn taken(&self, devices: &[UsbDevice]) -> bool {
        devices
            .iter()
            .any(|d| d.node == self.keyboard.node || Some(&d.node) == self.twin.as_ref())
    }
}

pub(super) fn connected(devices: &[UsbDevice]) -> Result<Option<Link>, &'static str> {
    let mut boards = devices.iter().filter(|d| d.model);
    let Some(keyboard) = boards.next() else {
        return Ok(None);
    };
    match (boards.next(), hub(devices, keyboard)) {
        (None, Some(hub)) => Ok(Some(Link {
            keyboard: keyboard.clone(),
            hub: hub.clone(),
            // Occupied beside a connected keyboard, it is another socket.
            twin: keyboard
                .twin
                .clone()
                .filter(|twin| devices.iter().all(|d| d.node != *twin)),
        })),
        _ => Err(AMBIGUOUS),
    }
}

/// The one usable configuration interface of the connected keyboard.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Endpoint {
    pub device: SupportedDevice,
    pub generation: PathBuf,
}

/// One successful look at the USB devices, between two readings of [`clock`].
pub(super) struct View {
    pub began: Duration,
    pub ended: Duration,
    pub devices: Vec<UsbDevice>,
    /// `None` while the interface is not ready. That is never an absence.
    pub endpoint: Option<Endpoint>,
}

/// What was seen, for the kept record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Seen {
    pub link: Link,
    pub endpoint: Endpoint,
    pub previous_number: u32,
    pub absent: Duration,
    /// Still the connection of the unclear change when recovery began. False
    /// after a computer restart or an earlier reconnection.
    pub same_connection_at_start: bool,
}

#[derive(Clone)]
enum State {
    /// No interval is running.
    Connect,
    Wait {
        link: Link,
        endpoint: Endpoint,
        since: Duration,
    },
    Unplug {
        link: Link,
        endpoint: Endpoint,
    },
    /// From the end of the first look without it to the start of the latest.
    Off {
        link: Link,
        endpoint: Endpoint,
        since: Duration,
        until: Duration,
    },
    /// Back at the same port after a complete absence. Its interface may still
    /// be starting. It may also connect more than once meanwhile, so `link` is
    /// the latest connection, or none for the moment.
    Back {
        link: Option<Link>,
        old: (Link, Endpoint),
        absent: Duration,
    },
    Done(Box<Seen>),
}

/// The order cannot be shortened: an uninterrupted wait while connected, a
/// watched absence, one new connection of the recorded keyboard. Nothing is
/// stored, so a restarted program begins with the full wait.
pub(super) struct PowerCycle {
    recorded: Recorded,
    state: State,
    last: Option<Duration>,
    restarted: Option<Restart>,
}

impl PowerCycle {
    /// Margin for stored charge once the cable is out. An assumption.
    pub const OFF: Duration = Duration::from_secs(10);
    /// Before asking for the cable, let any save finish. The one observed save
    /// took 1.6 seconds. A precaution, not a limit known from the firmware.
    pub const UNDISTURBED: Duration = SaveWindow::END_LIMIT;
    /// Longest time between the start of one look and the end of the next.
    pub const MAX_GAP: Duration = Duration::from_secs(1);

    pub fn new(recorded: Recorded) -> Self {
        Self {
            recorded,
            state: State::Connect,
            last: None,
            restarted: None,
        }
    }

    fn restart(&mut self, why: Restart) {
        if !matches!(self.state, State::Connect) {
            self.state = State::Connect;
            self.restarted = Some(why);
        }
    }

    /// Everything that needs an unbroken watch, so not the return after it.
    fn timed(&self) -> bool {
        !matches!(self.state, State::Back { .. })
    }

    /// The USB devices could not be read. Never counts as present or absent.
    pub fn unobserved(&mut self, now: Duration) -> Progress {
        if self
            .last
            .is_some_and(|last| now.saturating_sub(last) <= Self::MAX_GAP)
        {
            return self.progress();
        }
        if self.timed() {
            self.restart(Restart::NotWatched);
        }
        Progress {
            step: Step::CannotWatch,
            restarted: self.restarted,
        }
    }

    pub fn advance(&mut self, view: &View) -> Result<Progress, String> {
        let last = self.last.replace(view.began);
        // The absence is already complete once it is back. Only the new
        // connection matters then, and that is compared, not timed.
        if last.is_some_and(|last| view.ended.saturating_sub(last) > Self::MAX_GAP) && self.timed()
        {
            self.restart(Restart::NotWatched);
        }
        let now = connected(&view.devices)?;
        let same_endpoint =
            |old: &Endpoint| view.endpoint.as_ref().is_none_or(|current| current == old);
        let hub_stayed = |old: &Link| view.devices.contains(&old.hub);

        match (self.state.clone(), &now) {
            (
                State::Wait {
                    link,
                    endpoint,
                    since,
                },
                Some(current),
            ) if link == *current && same_endpoint(&endpoint) => {
                // Always the latest look at the socket, see `Link::taken`.
                let link = current.clone();
                self.state = if view.began.saturating_sub(since) >= Self::UNDISTURBED {
                    self.restarted = None;
                    State::Unplug { link, endpoint }
                } else {
                    State::Wait {
                        link,
                        endpoint,
                        since,
                    }
                };
            }
            (State::Wait { .. }, None) => self.restart(Restart::TooEarly),
            (State::Unplug { link, endpoint }, Some(current))
                if link == *current && same_endpoint(&endpoint) =>
            {
                self.state = State::Unplug {
                    link: current.clone(),
                    endpoint,
                }
            }
            (
                State::Unplug { link, .. }
                | State::Off { link, .. }
                | State::Back { old: (link, _), .. },
                None,
            ) if link.taken(&view.devices) => self.restart(Restart::PortTaken),
            (State::Unplug { link, endpoint }, None) if hub_stayed(&link) => {
                self.state = State::Off {
                    link,
                    endpoint,
                    since: view.ended,
                    until: view.ended,
                }
            }
            (
                State::Off {
                    link,
                    endpoint,
                    since,
                    ..
                },
                None,
            ) if hub_stayed(&link) => {
                self.state = State::Off {
                    link,
                    endpoint,
                    since,
                    until: view.began.max(since),
                }
            }
            // It left once more while it was starting. Nothing is added to the
            // absence.
            (State::Back { old, absent, .. }, None) if hub_stayed(&old.0) => {
                self.state = State::Back {
                    link: None,
                    old,
                    absent,
                }
            }
            (State::Unplug { .. } | State::Off { .. } | State::Back { .. }, None) => {
                self.restart(Restart::PortLost)
            }
            (
                State::Off {
                    link,
                    endpoint,
                    since,
                    until,
                },
                Some(current),
            ) if until - since >= Self::OFF => {
                self.state = Self::back(current, (link, endpoint), until - since)?;
            }
            (State::Off { .. }, Some(_)) => self.restart(Restart::TooSoon),
            (State::Back { old, absent, .. }, Some(current)) => {
                self.state = Self::back(current, old, absent)?
            }
            (State::Done(_), _) | (State::Connect, _) => {}
            _ => self.restart(Restart::Changed),
        }

        // The same look can begin the wait or complete the return.
        match (&self.state, now, &view.endpoint) {
            (State::Connect, Some(link), Some(endpoint)) => {
                if !self.recorded.same_device(&endpoint.device.instance_id) {
                    return Err(OTHER_KEYBOARD.into());
                }
                self.state = State::Wait {
                    link,
                    endpoint: endpoint.clone(),
                    since: view.ended,
                };
            }
            (
                State::Back {
                    link: Some(link),
                    old: (old, before),
                    absent,
                },
                Some(_),
                Some(endpoint),
            ) => {
                if !self.recorded.same_device(&endpoint.device.instance_id) {
                    return Err(OTHER_KEYBOARD.into());
                }
                if endpoint.generation == before.generation
                    || self.recorded.same_connection(&endpoint.generation)
                {
                    return Err(NOT_NEW.into());
                }
                self.state = State::Done(Box::new(Seen {
                    link: link.clone(),
                    endpoint: endpoint.clone(),
                    previous_number: old.keyboard.number,
                    absent: *absent,
                    same_connection_at_start: self.recorded.same_connection(&before.generation),
                }));
            }
            _ => (),
        }
        Ok(self.progress())
    }

    /// The keyboard after a complete absence: same port and hub, another number.
    fn back(current: &Link, old: (Link, Endpoint), absent: Duration) -> Result<State, String> {
        if (&current.keyboard.node, &current.hub) != (&old.0.keyboard.node, &old.0.hub) {
            return Err(OTHER_KEYBOARD.into());
        }
        if current.keyboard.number == old.0.keyboard.number {
            return Err(NOT_NEW.into());
        }
        Ok(State::Back {
            link: Some(current.clone()),
            old,
            absent,
        })
    }

    /// Only these steps look for an interface that is not known yet.
    pub fn needs_interface(&self) -> bool {
        matches!(self.state, State::Connect | State::Back { .. })
    }

    fn progress(&self) -> Progress {
        let last = self.last.unwrap_or_default();
        let step = match &self.state {
            State::Connect => Step::Connect,
            State::Wait { since, .. } => {
                Step::LeaveConnected(Self::UNDISTURBED.saturating_sub(last.saturating_sub(*since)))
            }
            State::Unplug { .. } => Step::Unplug,
            State::Off { since, until, .. } => {
                match Self::OFF.saturating_sub(until.saturating_sub(*since)) {
                    Duration::ZERO => Step::PlugIn,
                    left => Step::KeepUnplugged(left),
                }
            }
            State::Back { link: None, .. } => Step::PlugIn,
            State::Back { .. } => Step::Starting,
            State::Done(_) => Step::Returned,
        };
        Progress {
            step,
            restarted: self.restarted,
        }
    }

    pub fn returned(&self) -> Option<Seen> {
        match &self.state {
            State::Done(seen) => Some((**seen).clone()),
            _ => None,
        }
    }
}

#[cfg(test)]
#[path = "watch_tests.rs"]
pub(super) mod tests;
