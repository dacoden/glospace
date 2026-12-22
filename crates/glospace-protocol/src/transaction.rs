// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
//! One durable admission record for the supported model. A USB location is
//! not a serial number. Moving a serial-less board must not escape a stop.
use crate::{GmmkError, ProcessLock};
use serde::{Deserialize, Serialize};
use std::cell::Cell;
use std::fs::{self, File};
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::path::{Path, PathBuf};

const DOMAIN: &str = "glospace-342d-e3f0-transaction";
const STOP: &str = "Interrupted or uncertain keyboard transaction. Stop without retry. Run glospace-cli transaction-status and follow the recovery guide.";
const DEVICE: &str = "342d-e3f0";

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Target {
    Pair(u8, u8),
    Profile(u8),
    Switch(u8, u8),
    Calibration,
    Visualization,
    Reset,
}

impl Target {
    fn valid(self) -> bool {
        match self {
            Self::Pair(p, l) | Self::Switch(p, l) => p < 3 && l < 3,
            Self::Profile(p) => p < 3,
            _ => true,
        }
    }

    fn permits_command(self, command: u8) -> bool {
        matches!(
            (self, command),
            (Self::Switch(..), 5)
                | (Self::Pair(..) | Self::Profile(_), 4)
                | (Self::Pair(..), 0x1a | 7 | 8 | 0x0c | 0x51 | 0x11 | 0x1d)
                | (Self::Calibration, 0x1c | 0x1e)
                | (Self::Visualization, 0x1b)
                | (Self::Reset, 2)
        )
    }

    fn accepts(self, payload: &[u8]) -> bool {
        if payload.len() != 64 || !self.permits_command(payload[0]) {
            return false;
        }
        match (self, payload[0]) {
            (Self::Switch(p, l), 5) => payload[1..3] == [p, l],
            (Self::Pair(p, _) | Self::Profile(p), 4) => payload[1] == p && payload[2] <= 2,
            (Self::Pair(p, l), 0x1a) => payload[1] == (l << 4 | p),
            _ => true, // Other permitted commands have no selector operands.
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
enum Phase {
    Prepared,   // no mutating call permitted yet
    Submitting, // durable before the first potentially mutating call
    Submitted,  // at least one successful host submission, sequence still open
    Ambiguous,
    Completed, // all host steps including required checks returned successfully
    Recovered, // a Solid stop released after an observed power removal
}

impl Phase {
    fn unresolved(self) -> bool {
        matches!(self, Self::Submitting | Self::Submitted | Self::Ambiguous)
    }
}

/// Written only while the single exact shared Solid report is unresolved.
/// Other operations never carry it, so they never qualify for recovery.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
enum SolidStage {
    Open, // still running, or GloSpace ended before it could say more
    Sending,
    ConnectionLost,
    NotConfirmed,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Record {
    version: u8,
    device: u64,
    connection: u64,
    target: Target,
    first_command: u8,
    phase: Phase,
    selector_matched: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    solid: Option<SolidStage>,
}

impl Record {
    /// Builds that know only version 1 refuse the others and stay stopped.
    fn expected_version(&self) -> u8 {
        if self.solid.is_some() || self.phase == Phase::Recovered {
            2
        } else {
            1
        }
    }
}

fn home() -> Result<PathBuf, GmmkError> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .ok_or_else(|| error("Missing absolute HOME for keyboard safety state"))
}

fn error(e: impl std::fmt::Display) -> GmmkError {
    GmmkError::Coordination(e.to_string())
}

fn path(home: &Path) -> PathBuf {
    home.join(".local/state/glospace")
        .join(format!("{DEVICE}.json"))
}

fn load(file: &Path) -> Result<Option<Record>, GmmkError> {
    load_state(file).map(|(record, _)| record)
}

fn load_state(file: &Path) -> Result<(Option<Record>, bool), GmmkError> {
    let established = match fs::symlink_metadata(file.with_extension("initialized")) {
        Ok(meta) if meta.is_file() && meta.len() == 0 => true,
        Err(e) if e.kind() == io::ErrorKind::NotFound => false,
        _ => {
            return Err(error(
                "Invalid transaction history marker. Preserve state and stop.",
            ))
        }
    };
    match fs::symlink_metadata(file) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            if established {
                return Err(error(
                    "Missing established transaction record. Stop without retry.",
                ));
            }
            return Ok((None, false));
        }
        Ok(meta) if meta.is_file() && meta.len() <= 4096 => (),
        _ => {
            return Err(error(
                "Cannot trust transaction record. Preserve it and stop.",
            ))
        }
    }
    let record: Record = serde_json::from_slice(&fs::read(file).map_err(error)?)
        .map_err(|_| error("Invalid transaction record. Preserve it and stop."))?;
    let switch = matches!(record.target, Target::Switch(..));
    if record.version != record.expected_version()
        || (record.solid.is_some()
            && !(record.phase.unresolved()
                && matches!(record.target, Target::Pair(..))
                && record.first_command == 7))
        || !record.target.valid()
        || !record.target.permits_command(record.first_command)
        || (record.selector_matched
            && (!switch
                || matches!(
                    record.phase,
                    Phase::Prepared | Phase::Submitting | Phase::Submitted
                )))
        || (switch && record.phase == Phase::Completed && !record.selector_matched)
    {
        return Err(error("Incompatible keyboard transaction record. Stop."));
    }
    Ok((Some(record), established))
}

fn admit(file: &Path) -> Result<(Option<Record>, bool), GmmkError> {
    let state = load_state(file)?;
    match state.0.map(|r| r.phase) {
        Some(phase) if phase.unresolved() => Err(error(STOP)),
        _ => Ok(state),
    }
}

/// Why access is paused, in words for a person. Based on the record alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stop {
    pub reason: &'static str,
    /// A reviewed way out exists for this stop. See [`crate::recovery`].
    pub recoverable: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standing {
    Clear,
    /// Another GloSpace program is working with the keyboard right now.
    InUse,
    Stopped(Stop),
}

fn stop(record: Record) -> Option<Stop> {
    if !record.phase.unresolved() {
        return None;
    }
    let reason = match (record.solid, record.phase) {
        (Some(SolidStage::Open), Phase::Submitting) => {
            "GloSpace ended while sending a color change."
        }
        (Some(SolidStage::Open), _) => {
            "GloSpace ended while the keyboard was processing a color change."
        }
        (Some(SolidStage::Sending), _) => "A color change may not have reached the keyboard.",
        (Some(SolidStage::ConnectionLost), _) => "The connection was lost during a color change.",
        (Some(SolidStage::NotConfirmed), _) => {
            "The keyboard did not confirm the end of a color change."
        }
        (None, _) => "An earlier keyboard operation has an unclear result.",
    };
    Some(Stop {
        reason,
        recoverable: record.solid.is_some(),
    })
}

/// Offline. An unresolved record during another client's work is not a stop.
pub fn standing() -> Result<Standing, GmmkError> {
    standing_in(&home()?, || ProcessLock::acquire(DOMAIN))
}

fn standing_in(
    home: &Path,
    lock: impl FnOnce() -> Result<ProcessLock, GmmkError>,
) -> Result<Standing, GmmkError> {
    let file = path(home);
    if load(&file)?.and_then(stop).is_none() {
        return Ok(Standing::Clear);
    }
    let _lease = match lock() {
        Err(GmmkError::DeviceBusy) => return Ok(Standing::InUse),
        lease => lease?,
    };
    // Read again. The owner may have finished before the lease was free.
    Ok(load(&file)?
        .and_then(stop)
        .map_or(Standing::Clear, Standing::Stopped))
}

/// Offline summary only. Never opens HID or changes a record.
pub fn transaction_status() -> Result<String, GmmkError> {
    let Some(r) = load(&path(&home()?))? else {
        return Ok("No recorded transaction. Hardware state unknown.".into());
    };
    let detail = match r.phase {
        Phase::Prepared => "No submission started.",
        Phase::Completed if r.selector_matched => "Host sequence completed. Selector response matched. Hardware persistence and local save unverified.",
        Phase::Completed => {
            "Host sequence completed. Hardware persistence and local save unverified."
        }
        Phase::Recovered => {
            "Released after a power removal. The stopped record is kept. Stored settings unverified."
        }
        _ if r.solid.is_some() => {
            "In progress or stopped. Do not retry or remove the record. If no GloSpace program is working, use glospace-cli recover."
        }
        _ => "In progress or quarantined. Do not retry or remove the record.",
    };
    Ok(format!(
        "342d:e3f0 · {:?} · {:?} (zero-based) · first command {:02x}. {detail}",
        r.phase, r.target, r.first_command
    ))
}

fn store(file: &Path, record: Record) -> io::Result<()> {
    let dir = file.parent().unwrap();
    synced(dir, &serde_json::to_vec(&record)?)?
        .persist(file)
        .map_err(|e| e.error)?;
    sync_directory(dir)
}

/// A complete private file that is on disk before it gets a name.
fn synced(dir: &Path, content: &[u8]) -> io::Result<tempfile::NamedTempFile> {
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    tmp.write_all(content)?;
    tmp.as_file().sync_all()?;
    Ok(tmp)
}

fn sync_directory(dir: &Path) -> io::Result<()> {
    #[cfg(test)]
    tests::disk_fault(dir)?;
    File::open(dir)?.sync_all()
}

// Ordinary admission never depends on hash equality.
/// The keyboard and connection of one record. Equality is needed for a
/// recovery, but never enough: only fingerprints are stored.
#[derive(Clone, Debug)]
pub(crate) struct Recorded {
    device: u64,
    connection: u64,
    boot: String,
}

impl Recorded {
    /// The serial number if the keyboard reports one, otherwise the USB port.
    pub fn same_device(&self, identity: &str) -> bool {
        tag(identity) == self.device
    }

    pub fn same_connection(&self, generation: &Path) -> bool {
        connection_tag(&self.boot, generation) == self.connection
    }

    #[cfg(test)]
    pub fn fixture(identity: &str, generation: &Path) -> Self {
        let boot = "boot".to_owned();
        Self {
            device: tag(identity),
            connection: connection_tag(&boot, generation),
            boot,
        }
    }
}

fn boot_id() -> Result<String, GmmkError> {
    fs::read_to_string("/proc/sys/kernel/random/boot_id").map_err(error)
}

fn connection_tag(boot: &str, generation: &Path) -> u64 {
    tag(&format!("{boot}{}", generation.display()))
}

fn tag(value: &str) -> u64 {
    value.bytes().fold(0xcbf29ce484222325u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
    })
}

pub(crate) struct Journal {
    file: PathBuf,
    device: u64,
    connection: u64,
    writable: bool,
    target: Cell<Option<Target>>,
    record: Cell<Option<Record>>,
    durable: Cell<Option<Record>>,
    marker_required: Cell<bool>,
    poisoned: Cell<bool>,
    last_selector: Cell<Option<Target>>,
    solid: Cell<Option<crate::solid::SolidQualification>>,
    /// Host completion alone must not finish this transaction.
    unsettled: Cell<bool>,
    connection_lost: Cell<bool>,
    _domain: ProcessLock,
    state_lock: Option<File>,
}

impl Journal {
    pub fn open(identity: &str, generation: &Path, manual: bool) -> Result<Self, GmmkError> {
        let lock = if manual {
            ProcessLock::acquire_manual_transaction(DOMAIN)?
        } else {
            ProcessLock::acquire(DOMAIN)?
        };
        let boot = boot_id()?;
        Self::new(
            &home()?,
            identity,
            &format!("{boot}{}", generation.display()),
            manual,
            lock,
        )
    }

    fn new(
        home: &Path,
        identity: &str,
        connection: &str,
        writable: bool,
        lock: ProcessLock,
    ) -> Result<Self, GmmkError> {
        let file = path(home);
        let dir = file.parent().unwrap();
        // Keep a second stable lock independent of the runtime directory.
        // The systemd observer has read-only HOME and cannot create it.
        if writable {
            fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(dir)
                .map_err(error)?;
        }
        let state_lock = match fs::symlink_metadata(dir) {
            Err(e) if !writable && e.kind() == io::ErrorKind::NotFound => None,
            _ => Some(Self::lease_directory(dir)?),
        };
        let (durable, established) = admit(&file)?;
        Ok(Self::held(
            file,
            (tag(identity), tag(connection)),
            writable,
            (durable, established),
            lock,
            state_lock,
        ))
    }

    /// Lease a stop left by the exact shared Solid. It admits queries only.
    pub fn open_stopped() -> Result<Self, GmmkError> {
        let lock = ProcessLock::acquire_manual_transaction(DOMAIN)?;
        Self::stopped(&home()?, lock)
    }

    fn stopped(home: &Path, lock: ProcessLock) -> Result<Self, GmmkError> {
        let file = path(home);
        let state = Self::lease_directory(file.parent().unwrap())?;
        let (record, established) = load_state(&file)?;
        let record = record.ok_or_else(|| error("Nothing to recover."))?;
        match stop(record) {
            None => return Err(error("Nothing to recover.")),
            Some(stop) if !stop.recoverable => {
                return Err(error(
                    "No reviewed recovery exists for this operation. Keep the record and stop.",
                ))
            }
            _ => (),
        }
        Ok(Self::held(
            file,
            (record.device, record.connection),
            false,
            (Some(record), established),
            lock,
            Some(state),
        ))
    }

    pub fn recorded(&self) -> Result<Recorded, GmmkError> {
        Ok(Recorded {
            device: self.device,
            connection: self.connection,
            boot: boot_id()?,
        })
    }

    fn lease_directory(dir: &Path) -> Result<File, GmmkError> {
        let f = File::open(dir).map_err(error)?;
        if !fs::symlink_metadata(dir).map_err(error)?.is_dir() {
            return Err(error("Unsafe keyboard state directory"));
        }
        f.try_lock().map_err(|e| match e {
            fs::TryLockError::WouldBlock => GmmkError::DeviceBusy,
            fs::TryLockError::Error(e) => error(e),
        })?;
        Ok(f)
    }

    /// Keep the stopped record under a new name, then release the stop. Only
    /// [`crate::recovery`] can supply the evidence. Every error text says what
    /// the record on disk now means.
    pub fn release(&self, evidence: crate::recovery::Evidence) -> Result<(), String> {
        let paused = |e: &dyn std::fmt::Display| {
            format!("The recovery was not saved ({e}). Access stays paused.")
        };
        self.healthy().map_err(|e| paused(&e))?;
        let record = self
            .durable
            .get()
            .filter(|r| stop(*r).is_some_and(|s| s.recoverable))
            .filter(|_| !self.writable && self.target.get().is_none())
            .ok_or("Nothing to recover.")?;
        self.keep(record, evidence).map_err(|e| {
            self.poison();
            paused(&e)
        })?;
        self.transition(record, Phase::Recovered).map_err(|e| {
            match load(&self.file).map(|r| r.and_then(stop)) {
                Ok(Some(_)) => paused(&e),
                // The checks had passed and the stopped record is kept.
                _ => format!(
                    "The recovery finished, but the disk did not confirm it ({e}). Access may be available now and paused again after a restart. Check the disk before any change."
                ),
            }
        })
    }

    /// Under a number that was never used. The file is complete and on disk
    /// before it gets that name.
    fn keep(&self, record: Record, evidence: crate::recovery::Evidence) -> Result<(), GmmkError> {
        let original = fs::read_to_string(&self.file).map_err(error)?;
        if serde_json::from_str::<Record>(&original).ok() != Some(record) {
            return Err(error("Keyboard transaction record changed"));
        }
        let kept = serde_json::to_vec_pretty(&serde_json::json!({
            "record": record,
            "original_text": original,
            "recovery": evidence.0,
        }))
        .map_err(error)?;
        let dir = self.file.parent().unwrap();
        let mut archive = synced(dir, &kept).map_err(error)?;
        for n in 1..=999 {
            let name = dir.join(format!("{DEVICE}.stopped-{n}.json"));
            match archive.persist_noclobber(name) {
                Ok(_) => return sync_directory(dir).map_err(error),
                Err(e) if e.error.kind() == io::ErrorKind::AlreadyExists => archive = e.file,
                Err(e) => return Err(error(e.error)),
            }
        }
        Err(error("Too many kept records"))
    }

    fn held(
        file: PathBuf,
        (device, connection): (u64, u64),
        writable: bool,
        (durable, established): (Option<Record>, bool),
        lock: ProcessLock,
        state_lock: Option<File>,
    ) -> Self {
        Self {
            file,
            device,
            connection,
            writable,
            target: Cell::new(None),
            record: Cell::new(None),
            poisoned: Cell::new(false),
            last_selector: Cell::new(None),
            solid: Cell::new(None),
            unsettled: Cell::new(false),
            connection_lost: Cell::new(false),
            _domain: lock,
            state_lock,
            durable: Cell::new(durable),
            marker_required: Cell::new(established),
        }
    }

    /// A possibly sent change without a confirmed end is on record.
    pub fn unresolved(&self) -> bool {
        self.durable.get().is_some_and(|r| r.phase.unresolved())
    }

    /// One fixed payload, and host success alone cannot finish it.
    pub fn exact_solid(&self) -> bool {
        self.solid.get().is_some() && self.unsettled.get()
    }

    /// Only for the wording of a stop. It never changes what is admitted.
    pub fn note_connection_lost(&self) {
        self.connection_lost.set(true);
    }

    pub fn healthy(&self) -> Result<(), GmmkError> {
        if self.poisoned.get() {
            return Err(error(STOP));
        }
        self.check_state().inspect_err(|_| self.poison())
    }

    // The lock is on an inode. A replacement at the same path may belong
    // to another client. Compare with the last durable state, independent
    // of in-memory selector observations.
    fn check_state(&self) -> Result<(), GmmkError> {
        let directory = fs::symlink_metadata(self.file.parent().unwrap());
        if let Some(held) = &self.state_lock {
            let old = held.metadata().map_err(error)?;
            let current = directory.map_err(error)?;
            if (old.dev(), old.ino()) != (current.dev(), current.ino()) {
                return Err(error("Keyboard state directory changed. Stop."));
            }
        } else if !matches!(directory, Err(e) if e.kind() == io::ErrorKind::NotFound) {
            return Err(GmmkError::DeviceBusy);
        }
        let (record, established) = load_state(&self.file)?;
        if self.marker_required.get() && !established {
            return Err(error(
                "Lost transaction history marker. Preserve state and stop.",
            ));
        }
        if record != self.durable.get() {
            return Err(error("Keyboard transaction record changed. Stop."));
        }
        Ok(())
    }

    fn transition(&self, mut record: Record, phase: Phase) -> Result<(), GmmkError> {
        self.check_state().inspect_err(|_| self.poison())?;
        let sending = record.phase == Phase::Submitting;
        record.phase = phase;
        record.solid = match phase {
            _ if self.solid.get().is_none() => None,
            Phase::Submitting | Phase::Submitted => Some(SolidStage::Open),
            Phase::Ambiguous if self.connection_lost.get() => Some(SolidStage::ConnectionLost),
            Phase::Ambiguous if sending => Some(SolidStage::Sending),
            Phase::Ambiguous => Some(SolidStage::NotConfirmed),
            _ => None,
        };
        record.version = record.expected_version();
        if let Err(e) = store(&self.file, record) {
            self.poison();
            // The new record may already be visible without being safely on
            // disk. Show the last confirmed one again, so that no client acts
            // on an unconfirmed release. If this fails too, nothing better is
            // known and the caller reports the error.
            if let Some(confirmed) = self.durable.get() {
                if load(&self.file).ok().flatten() != Some(confirmed) {
                    if let Err(again) = store(&self.file, confirmed) {
                        return Err(error(format!(
                            "{e}, then {again}. A power failure can still change the record"
                        )));
                    }
                }
            }
            return Err(error(e));
        }
        self.durable.set(Some(record));
        self.record.set(Some(record));
        Ok(())
    }

    pub fn check_actuation(&self, p: u8, l: u8) -> Result<(), GmmkError> {
        if self.target.get() != Some(Target::Pair(p, l)) {
            return Err(error("Travel target differs from captured context"));
        }
        Ok(())
    }

    pub fn begin_query(&self) -> Result<(), GmmkError> {
        self.last_selector.set(None);
        if self.solid.get().is_some() {
            self.poison();
            return Err(error(
                "No follow-up query during a shared Solid transaction",
            ));
        }
        Ok(())
    }

    /// Narrow an already admitted action after its existing context check.
    /// No new scope, journal format, credential or grant of write access.
    pub fn restrict_solid(&self, solid: crate::solid::SolidQualification) -> Result<(), GmmkError> {
        self.healthy()?;
        if self.record.get().is_some()
            || self.solid.get().is_some()
            || !matches!(self.target.get(), Some(Target::Pair(..)))
            || self.target.get() != self.last_selector.take()
        {
            self.poison();
            return Err(error(
                "Shared Solid requires the checked active pair before submission",
            ));
        }
        self.solid.set(Some(solid));
        Ok(())
    }

    /// Host success then leaves a stop unless the save was seen to settle.
    pub fn require_settling(&self) {
        self.unsettled.set(true);
    }

    pub fn settle(&self, _: crate::solid::SaveSettled) {
        self.unsettled.set(false);
    }

    pub fn before_send(&self, payload: &[u8]) -> Result<(), GmmkError> {
        self.healthy()?;
        self.last_selector.set(None);
        if let Some(expected) = self.solid.get() {
            if self.record.get().is_some() || payload != expected.operation().payload() {
                self.poison();
                return Err(error("Unexpected or repeated shared Solid report"));
            }
        }
        // Never allow a caught failure in first-send preparation to skip
        // Submitting, or a nested send before the first transfer returned.
        if self
            .record
            .get()
            .is_some_and(|r| r.phase != Phase::Submitted)
        {
            self.poison();
            return Err(error("Invalid transaction phase for another report"));
        }
        let target = self
            .target
            .get()
            .filter(|t| t.accepts(payload))
            .ok_or_else(|| error("Command outside an authorized submission"))?;
        if self.record.get().is_none() {
            let directory = self.file.parent().unwrap();
            let held = self
                .state_lock
                .as_ref()
                .ok_or_else(|| error("Missing state lease"))?;
            // Also cover a previous process killed during directory creation.
            for parent in directory.ancestors().skip(1).take(3) {
                File::open(parent)
                    .and_then(|f| f.sync_all())
                    .map_err(error)?;
            }
            let r = Record {
                version: 1,
                device: self.device,
                connection: self.connection,
                target,
                first_command: payload[0],
                phase: Phase::Prepared,
                selector_matched: false,
                solid: None,
            };
            self.transition(r, Phase::Prepared)?;
            // A missing file used to look like a first run. Install the
            // witness only once Prepared is durable, before any submission.
            // Legacy records without it remain readable.
            let marker = self.file.with_extension("initialized");
            match File::create_new(marker) {
                Ok(f) => f.sync_all().map_err(error)?,
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => (),
                Err(e) => return Err(error(e)),
            }
            self.marker_required.set(true);
            held.sync_all().map_err(error)?;
            self.transition(r, Phase::Submitting)?;
        }
        Ok(())
    }

    pub fn after_send(&self) -> Result<(), GmmkError> {
        if let Some(record) = self.record.get().filter(|r| r.phase == Phase::Submitting) {
            self.transition(record, Phase::Submitted)?;
        }
        Ok(())
    }

    pub fn capture_selector(&self, response: &[u8]) {
        let pair = crate::GmmkDevice::parse_profile_response(response).ok();
        self.last_selector
            .set(pair.map(|(p, l)| Target::Pair(p, l)));
        if let Some(mut r) = self.record.get() {
            if let Target::Switch(p, l) = r.target {
                r.selector_matched = pair == Some((p, l));
                self.record.set(Some(r));
            }
        }
    }

    pub fn poison(&self) {
        self.poisoned.set(true);
    }

    pub fn run<T>(
        &self,
        target: Target,
        action: impl FnOnce() -> Result<T, String>,
    ) -> Result<T, String> {
        self.healthy().map_err(|e| e.to_string())?;
        if !self.writable
            || !target.valid()
            || self.target.get().is_some()
            || self.solid.get().is_some()
        {
            return Err("Invalid, nested or observation-only submission".into());
        }
        self.target.set(Some(target));
        // Poison on unwind even if the caller catches the panic and retains the handle.
        struct Guard<'a>(&'a Journal);
        impl Drop for Guard<'_> {
            fn drop(&mut self) {
                if self.0.target.take().is_some() {
                    self.0.poison();
                }
            }
        }
        let _guard = Guard(self);
        let mut result = action();
        self.target.set(None);
        if self.unsettled.take() {
            result = result.and(Err("Host commands sent, save not seen to settle.".into()));
        }
        let Some(record) = self.record.take() else {
            return result.and(Err("No mutating command submitted".into()));
        };
        if record.phase == Phase::Prepared {
            return result.and(Err("Submission intent could not be made durable".into()));
        }
        if result.is_err()
            || self.poisoned.get()
            || record.phase != Phase::Submitted
            || (matches!(record.target, Target::Switch(..)) && !record.selector_matched)
        {
            self.poison();
            let _ = self.transition(record, Phase::Ambiguous);
            return Err(format!("{} {STOP}", result.err().unwrap_or_default()));
        }
        self.transition(record, Phase::Completed).map_err(|e| {
            self.poison();
            format!(
                "Host commands submitted. Cannot finalize transaction. {e}. Stop without retry."
            )
        })?;
        self.record.set(None);
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    fn client(home: &Path, manual: bool) -> Result<Journal, GmmkError> {
        let lock = ProcessLock::acquire_file(&home.join("lease"))?;
        Journal::new(home, "fixture", "generation-2", manual, lock)
    }

    fn send(j: &Journal, command: u8) -> Result<(), String> {
        let mut payload = [0; 64];
        payload[0] = command;
        j.before_send(&payload).map_err(|e| e.to_string())?;
        j.after_send().map_err(|e| e.to_string())
    }

    #[test]
    fn client_process() {
        let _alone = no_spawning();
        let Some(root) = std::env::var_os("GLOSPACE_OFFLINE_CRASH_ROOT") else {
            return;
        };
        let root = PathBuf::from(root);
        let stage = std::env::var("GLOSPACE_OFFLINE_EXIT").unwrap();
        if stage == "observer" {
            assert!(matches!(client(&root, false), Err(GmmkError::DeviceBusy)));
            return;
        }
        let j = client(&root, true).unwrap();
        if let Some(point) = stage.strip_prefix("solid-") {
            let _ = solid_session(&j, &[(3000, Some(PassiveReport::StatusEnd))], |step| {
                if format!("{step:?}").to_lowercase().starts_with(point) {
                    std::process::exit(42);
                }
                Ok(())
            });
            unreachable!("{stage}");
        }
        j.run(Target::Pair(0, 0), || {
            if stage == "prepared" {
                j.transition(
                    Record {
                        version: 1,
                        device: j.device,
                        connection: j.connection,
                        target: Target::Pair(0, 0),
                        first_command: 7,
                        phase: Phase::Prepared,
                        selector_matched: false,
                        solid: None,
                    },
                    Phase::Prepared,
                )
                .unwrap();
                std::process::exit(42);
            }
            if stage == "preflight" {
                std::process::exit(42);
            }
            observed(&j, 0, 0);
            j.restrict_solid(solid().qualification(crate::VersionEvidence::SupportPackageMatch))
                .unwrap();
            j.before_send(solid().payload()).unwrap();
            assert!(matches!(
                load(&j.file).unwrap().unwrap().phase,
                Phase::Submitting
            ));
            if stage == "transfer" {
                std::process::exit(42);
            }
            j.after_send().unwrap();
            if stage == "settling" {
                // Killed while waiting for the processing pair.
                j.require_settling();
                std::process::exit(42);
            }
            if stage == "verification" {
                std::process::exit(42);
            }
            Ok(())
        })
        .unwrap();
        // Model termination after all hardware checks, before local persistence.
        std::process::exit(42)
    }

    use crate::coordination::spawning::{no_spawning, spawning};

    fn child(root: &Path, stage: &str) -> i32 {
        let _alone = spawning();
        Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "transaction::tests::client_process"])
            .env("GLOSPACE_OFFLINE_CRASH_ROOT", root)
            .env("GLOSPACE_OFFLINE_EXIT", stage)
            .output()
            .unwrap()
            .status
            .code()
            .unwrap()
    }

    #[test]
    fn process_death_and_competing_observer_obey_the_durable_boundary() {
        for stage in [
            "preflight",
            "prepared",
            "transfer",
            "verification",
            "settling",
            "solid-listening",
            "solid-ready",
            "solid-sending",
            "solid-submitted",
            "solid-quiet",
            "local_save",
        ] {
            let tmp = tempfile::tempdir().unwrap();
            let root = tmp.path();
            let j = client(root, true).unwrap();
            assert_eq!(child(root, "observer"), 0);
            let second = ProcessLock::acquire_file(&root.join("other-runtime")).unwrap();
            assert!(matches!(
                Journal::new(root, "fixture", "generation-2", false, second),
                Err(GmmkError::DeviceBusy)
            ));
            drop(j);
            assert_eq!(child(root, stage), 42);
            let block = matches!(
                stage,
                "transfer" | "verification" | "settling" | "solid-submitted" | "solid-quiet"
            );
            assert_eq!(client(root, false).is_err(), block);
            assert_eq!(client(root, true).is_err(), block);
            // New runtime lease, boot, port and identity cannot clear an old ambiguity.
            let lock = ProcessLock::acquire_file(&root.join("other-lease")).unwrap();
            assert_eq!(
                Journal::new(root, "changed", "another boot", true, lock).is_err(),
                block
            );
            let phase = load(&path(root)).unwrap().map(|r| r.phase);
            assert_eq!(
                phase,
                match stage {
                    "preflight" | "solid-listening" | "solid-ready" | "solid-sending" => None,
                    "prepared" => Some(Phase::Prepared),
                    "transfer" => Some(Phase::Submitting),
                    "verification" | "settling" | "solid-submitted" | "solid-quiet" => {
                        Some(Phase::Submitted)
                    }
                    _ => Some(Phase::Completed),
                }
            );
        }
    }

    #[test]
    fn partial_batches_stop_and_unwind_cannot_reuse_the_handle() {
        let _alone = no_spawning();
        for panic in [false, true] {
            let tmp = tempfile::tempdir().unwrap();
            let j = client(tmp.path(), true).unwrap();
            let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                j.run(Target::Pair(1, 2), || {
                    send(&j, 7)?;
                    send(&j, 12)?;
                    if panic {
                        panic!("interrupted");
                    }
                    Err::<(), _>("context changed".into())
                })
            }));
            assert_eq!(outcome.is_err(), panic);
            assert!(j.healthy().is_err());
            let record = load(&j.file).unwrap().unwrap();
            assert_eq!(record.target, Target::Pair(1, 2));
            assert_eq!(
                record.phase,
                if panic {
                    Phase::Submitted
                } else {
                    Phase::Ambiguous
                }
            );
            drop(j);
            assert!(client(tmp.path(), false).is_err());
        }
    }

    #[test]
    fn maintenance_wrong_target_and_unknown_commands_never_begin_selective_io() {
        let _alone = no_spawning();
        let tmp = tempfile::tempdir().unwrap();
        let observer = client(tmp.path(), false).unwrap();
        assert!(observer.run::<()>(Target::Reset, || panic!()).is_err());
        drop(observer);
        let j = client(tmp.path(), true).unwrap();
        assert!(send(&j, 7).is_err());
        for cmd in [2, 4, 5, 0x13, 0x16, 0x1a, 0x1b, 0x1c, 0x1e, 0xff] {
            assert!(j.run(Target::Pair(1, 2), || send(&j, cmd)).is_err());
        }
        assert!(!j.file.exists());
        j.run(Target::Pair(1, 2), || {
            assert!(j.check_actuation(1, 0).is_err());
            assert!(j.check_actuation(1, 2).is_ok());
            send(&j, 7)
        })
        .unwrap();
        j.run(Target::Pair(0, 0), || {
            for cmd in [0x1d, 0x1a, 4, 0x11, 7, 8, 0x0c, 0x51] {
                send(&j, cmd)?;
            }
            Ok(())
        })
        .unwrap();
        assert!(admit(&j.file).is_ok());
    }

    #[test]
    fn inferred_or_mismatched_selector_cannot_complete_switch() {
        let _alone = no_spawning();
        for observed in [None, Some(0), Some(1)] {
            let tmp = tempfile::tempdir().unwrap();
            let j = client(tmp.path(), true).unwrap();
            let r = j.run(Target::Switch(0, 0), || {
                send(&j, 5)?;
                if let Some(p) = observed {
                    let mut reply = [0; 65];
                    reply[1] = 0x85;
                    reply[2] = p;
                    j.capture_selector(&reply);
                }
                Ok(())
            });
            assert_eq!(r.is_ok(), observed == Some(0));
            assert_eq!(admit(&j.file).is_ok(), observed == Some(0));
        }
    }

    #[test]
    fn replaced_state_never_receives_a_followup_or_completion() {
        let _alone = no_spawning();
        for replace_dir in [false, true] {
            for more_pages in [false, true] {
                let tmp = tempfile::tempdir().unwrap();
                let j = client(tmp.path(), true).unwrap();
                let dir = j.file.parent().unwrap();
                let mut other = None;
                let result = j.run(Target::Pair(0, 0), || {
                    send(&j, 7)?;
                    let mut r = load(&j.file).unwrap().unwrap();
                    if replace_dir {
                        fs::rename(dir, tmp.path().join("old")).unwrap();
                        fs::create_dir(dir).unwrap();
                    } else {
                        r.device += 1;
                    }
                    store(&j.file, r).unwrap();
                    other = Some(r);
                    if more_pages {
                        assert!(send(&j, 8).is_err());
                    }
                    Ok(())
                });
                assert!(result.is_err());
                assert!(j.healthy().is_err());
                assert_eq!(
                    load(&j.file).unwrap().unwrap().device,
                    other.unwrap().device
                );
                assert!(admit(&j.file).is_err());
            }
        }
    }

    #[test]
    fn missing_established_record_blocks_existing_and_new_clients() {
        let _alone = no_spawning();
        let tmp = tempfile::tempdir().unwrap();
        let j = client(tmp.path(), true).unwrap();
        let result = j.run(Target::Pair(0, 0), || {
            send(&j, 7)?;
            fs::remove_file(&j.file).unwrap();
            assert!(send(&j, 8).is_err());
            Ok(())
        });
        assert!(result.is_err());
        drop(j);
        assert!(client(tmp.path(), false).is_err());
        assert!(client(tmp.path(), true).is_err());
    }

    #[test]
    fn unavailable_state_after_transfer_preserves_last_unresolved_boundary() {
        let _alone = no_spawning();
        for phase in [Phase::Submitting, Phase::Submitted] {
            let tmp = tempfile::tempdir().unwrap();
            let root = tmp.path();
            let j = client(root, true).unwrap();
            let dir = j.file.parent().unwrap();
            let offline = root.join("offline");
            let result = j.run(Target::Pair(0, 0), || {
                let mut payload = [0; 64];
                payload[0] = 7;
                j.before_send(&payload).unwrap();
                if phase == Phase::Submitted {
                    j.after_send().unwrap();
                }
                // Lose access just before recording submission or completion.
                fs::rename(dir, &offline).unwrap();
                if phase == Phase::Submitting {
                    j.after_send().map_err(|e| e.to_string())?;
                }
                Ok(())
            });
            assert!(result.is_err());
            assert!(j.healthy().is_err());
            fs::rename(&offline, dir).unwrap();
            drop(j);
            assert_eq!(load(&path(root)).unwrap().unwrap().phase, phase);
            assert!(client(root, false).is_err());
            assert!(client(root, true).is_err());
        }
    }

    #[test]
    fn missing_durability_malformed_and_future_records_fail_closed() {
        let _alone = no_spawning();
        let tmp = tempfile::tempdir().unwrap();
        let j = client(tmp.path(), true).unwrap();
        let dir = j.file.parent().unwrap();
        fs::create_dir_all(dir).unwrap();
        fs::create_dir(&j.file).unwrap(); // force atomic replacement to fail
        assert!(j.run(Target::Pair(0, 0), || send(&j, 7)).is_err());
        assert!(j.record.get().is_none());
        assert!(admit(&j.file).is_err());
        fs::remove_dir(&j.file).unwrap();
        fs::write(&j.file, b"{").unwrap();
        assert!(admit(&j.file).is_err());
        let mut r = Record {
            version: 2,
            device: 0,
            connection: 0,
            target: Target::Reset,
            first_command: 2,
            phase: Phase::Prepared,
            selector_matched: false,
            solid: None,
        };
        store(&j.file, r).unwrap();
        assert!(admit(&j.file).is_err());
        r.version = 1;
        store(&j.file, r).unwrap();
        assert!(admit(&j.file).is_ok());
        // Structurally valid JSON cannot turn an inconsistent record into admission.
        r.phase = Phase::Completed;
        r.target = Target::Switch(0, 0);
        for command in [2, 5] {
            r.first_command = command;
            store(&j.file, r).unwrap();
            assert!(admit(&j.file).is_err());
        }
        r.selector_matched = true;
        r.phase = Phase::Prepared;
        store(&j.file, r).unwrap();
        assert!(admit(&j.file).is_err());
        r.phase = Phase::Completed;
        store(&j.file, r).unwrap();
        assert!(admit(&j.file).is_ok());
    }

    fn observed(j: &Journal, p: u8, l: u8) {
        j.begin_query().unwrap();
        let mut reply = [0; 65];
        reply[..4].copy_from_slice(&[0, 0x85, p, l]);
        j.capture_selector(&reply);
    }

    #[test]
    fn host_success_alone_never_completes_a_save_that_must_settle() {
        let _alone = no_spawning();
        use crate::{solid::*, supervised::PassiveReport::*};
        let ms = std::time::Duration::from_millis;
        for (reports, settles) in [
            (vec![], false),
            (vec![StatusStart], false),
            (vec![StatusEnd], false),
            (vec![StatusStart, StatusEnd], true),
            (vec![StatusStart, StatusEnd, StatusStart], false),
        ] {
            let tmp = tempfile::tempdir().unwrap();
            let j = client(tmp.path(), true).unwrap();
            let result = j.run(Target::Pair(0, 0), || {
                observed(&j, 0, 0);
                j.restrict_solid(
                    solid().qualification(crate::VersionEvidence::SupportPackageMatch),
                )
                .unwrap();
                j.require_settling();
                let t = std::time::Instant::now();
                let mut window = SaveWindow::open(t, SaveWindow::QUIET);
                assert_eq!(window.advance(t + ms(3000), None), SaveDecision::Submit);
                j.before_send(solid().payload()).unwrap();
                j.after_send().unwrap();
                window.submitted(t + ms(4000), t + ms(4000));
                for r in reports {
                    let _ = window.advance(t + ms(4100), Some(r));
                }
                // The caller swallows every other outcome and reports success.
                if let SaveDecision::Settled(done) = window.advance(t + ms(40_000), None) {
                    j.settle(done);
                }
                Ok(())
            });
            assert_eq!(result.is_ok(), settles);
            let expected = if settles {
                Phase::Completed
            } else {
                assert!(result.unwrap_err().contains("not seen to settle"));
                Phase::Ambiguous
            };
            assert_eq!(load(&j.file).unwrap().unwrap().phase, expected);
            assert_eq!(admit(&j.file).is_err(), !settles);
        }
    }

    use crate::solid::{session::*, SolidStep};
    use crate::supervised::PassiveReport;

    struct Script<'a> {
        journal: &'a Journal,
        pair: u8,
        began: std::time::Instant,
        lost: bool,
    }

    impl Link for Script<'_> {
        fn selector(&self) -> Result<Vec<u8>, String> {
            self.journal.begin_query().map_err(|e| e.to_string())?;
            let mut response = vec![0; 65];
            response[1..3].copy_from_slice(&[133, self.pair]);
            self.journal.capture_selector(&response);
            Ok(response)
        }
        fn restrict(&self) -> Result<(), String> {
            let q = solid().qualification(crate::VersionEvidence::SupportPackageMatch);
            self.journal.restrict_solid(q).map_err(|e| e.to_string())
        }
        fn send(&self) -> Result<(std::time::Instant, std::time::Instant), String> {
            let text = |e: GmmkError| e.to_string();
            // What the transport asks the release policy about at this moment.
            assert!(self.journal.exact_solid());
            self.journal.before_send(solid().payload()).map_err(text)?;
            if self.lost {
                self.journal.poison();
                return Err("Device disconnected".into());
            }
            self.journal.after_send().map_err(text)?;
            Ok((self.began, self.began))
        }
    }

    /// Real journal and sequence with scripted receipts. Milliseconds count
    /// from the start. The quiet interval ends at 1000, the report leaves at
    /// 1500 and the start marker arrives at 1600.
    fn solid_session(
        j: &Journal,
        after: &[(u64, Option<PassiveReport>)],
        mut observe: impl FnMut(SolidStep) -> Result<(), String>,
    ) -> Result<(), String> {
        solid_script(j, (0, false), &[], after, &mut observe)
    }

    fn solid_script(
        j: &Journal,
        (pair, lost): (u8, bool),
        before: &[(u64, Option<PassiveReport>)],
        after: &[(u64, Option<PassiveReport>)],
        observe: &mut dyn FnMut(SolidStep) -> Result<(), String>,
    ) -> Result<(), String> {
        let ms = std::time::Duration::from_millis;
        // Slightly ahead, so the first interval is over at 1000 whatever the load.
        let t = std::time::Instant::now() + ms(60_000);
        let (tx, rx) = std::sync::mpsc::channel();
        let push = |n, report: Option<PassiveReport>| {
            let length = if report.is_some() { 4 } else { 0 };
            let at = t + ms(n);
            tx.send(Ok(Receipt { at, length, report })).unwrap();
        };
        before.iter().for_each(|(n, r)| push(*n, *r));
        push(1000, None);
        let link = Script {
            journal: j,
            pair,
            began: t + ms(1500),
            lost,
        };
        // Later receipts must not be queued before the last look at the input.
        let mut step = |s| {
            if matches!(s, SolidStep::Submitted { .. }) && !after.is_empty() {
                push(1600, Some(PassiveReport::StatusStart));
                after.iter().for_each(|(n, r)| push(*n, *r));
                push(40_000, None);
            } else if matches!(s, SolidStep::Submitted { .. }) {
                push(40_000, None);
            }
            observe(s)
        };
        j.run(Target::Pair(0, 0), || {
            settle_one(j, &link, (0, 0), ms(1000), &rx, &mut step)
        })
    }

    #[test]
    fn settled_solid_completes_only_after_one_ordered_pair_and_the_observer() {
        let _alone = no_spawning();
        use PassiveReport::*;
        let end = (4300, Some(StatusEnd));
        for (after, completes) in [
            (vec![end], true),
            (vec![(2000, Some(OtherReport(Some(1)))), end], true),
            (vec![], false),                                 // no start
            (vec![(2000, None)], false),                     // no end
            (vec![end, (4400, Some(StatusStart))], false),   // second save
            (vec![(1700, Some(StatusStart)), end], false),   // repeated start
            (vec![end, (4400, Some(StatusEnd))], false),     // repeated end
            (vec![(2000, Some(Profile(0, 1))), end], false), // layer control
            (vec![(2000, Some(InvalidStatus)), end], false),
            (vec![(32_000, Some(StatusEnd))], false), // late end
        ] {
            let tmp = tempfile::tempdir().unwrap();
            let j = client(tmp.path(), true).unwrap();
            let mut steps = Vec::new();
            let result = solid_session(&j, &after, |s| {
                steps.push(s);
                Ok(())
            });
            assert_eq!(result.is_ok(), completes, "{after:?} {result:?}");
            let sent = |s: &&SolidStep| matches!(s, SolidStep::Submitted { .. });
            assert_eq!(steps.iter().filter(sent).count(), 1);
            assert_eq!(
                matches!(steps.last(), Some(SolidStep::Quiet { .. })),
                completes
            );
            let phase = load(&j.file).unwrap().unwrap().phase;
            assert_eq!(phase == Phase::Completed, completes);
            assert_eq!(phase == Phase::Ambiguous, !completes);
            assert!(solid_session(&j, &[end], |_| Ok(())).is_err());
            drop(j);
            assert_eq!(client(tmp.path(), true).is_err(), !completes);
        }
    }

    #[test]
    fn settled_solid_stops_before_or_after_submission_without_a_second_report() {
        let _alone = no_spawning();
        use PassiveReport::*;
        let end = [(4300, Some(StatusEnd))];
        // Nothing sent: wrong pair, activity while listening, observer refusal.
        for (pair, before, refuse) in [
            (1, vec![], ""),
            (0, vec![(10, Some(StatusEnd))], ""),
            (0, vec![(10, Some(Profile(0, 0)))], ""),
            (0, vec![], "Listening"),
            (0, vec![], "Ready"),
            (0, vec![], "Sending"),
        ] {
            let tmp = tempfile::tempdir().unwrap();
            let j = client(tmp.path(), true).unwrap();
            let result = solid_script(&j, (pair, false), &before, &end, &mut |s| {
                assert!(!matches!(s, SolidStep::Submitted { .. }));
                if !refuse.is_empty() && format!("{s:?}").starts_with(refuse) {
                    return Err("Refused".into());
                }
                Ok(())
            });
            assert!(result.is_err());
            assert_eq!(load(&j.file).unwrap(), None);
            drop(j);
            assert!(client(tmp.path(), true).is_ok());
        }
        // Possibly sent: lost transfer, observer refusal, lost input.
        for (lost, refuse) in [
            (true, "none"),
            (false, "Submitted"),
            (false, "Report"),
            (false, "Quiet"),
        ] {
            let tmp = tempfile::tempdir().unwrap();
            let j = client(tmp.path(), true).unwrap();
            let result = solid_script(&j, (0, lost), &[], &end, &mut |s| {
                if format!("{s:?}").starts_with(refuse) {
                    return Err("Refused".into());
                }
                Ok(())
            });
            assert!(result.is_err());
            assert_eq!(load(&j.file).unwrap().unwrap().phase, Phase::Ambiguous);
            drop(j);
            assert!(client(tmp.path(), true).is_err());
        }
        // A replaced connection is found after settling and still keeps the stop.
        let tmp = tempfile::tempdir().unwrap();
        let j = client(tmp.path(), true).unwrap();
        let link = solid_session(&j, &end, |s| match s {
            SolidStep::Quiet { .. } => {
                fs::rename(j.file.parent().unwrap(), tmp.path().join("moved")).unwrap();
                fs::create_dir(j.file.parent().unwrap()).map_err(|e| e.to_string())
            }
            _ => Ok(()),
        });
        assert!(link.is_err());
        let moved = tmp.path().join("moved/342d-e3f0.json");
        assert_eq!(load(&moved).unwrap().unwrap().phase, Phase::Submitted);
        let tmp = tempfile::tempdir().unwrap();
        let j = client(tmp.path(), true).unwrap();
        let replaced = j.run(Target::Pair(0, 0), || {
            send(&j, 7)?;
            Err::<(), _>("Connection replaced".into())
        });
        assert!(replaced.is_err() && admit(&j.file).is_err());
        for (receipts, sent) in [(0, false), (1, true)] {
            let tmp = tempfile::tempdir().unwrap();
            let j = client(tmp.path(), true).unwrap();
            let (tx, rx) = std::sync::mpsc::channel();
            let at = std::time::Instant::now() + std::time::Duration::from_secs(60);
            for _ in 0..receipts {
                let (length, report) = (0, None);
                tx.send(Ok(Receipt { at, length, report })).unwrap();
            }
            let link = Script {
                journal: &j,
                pair: 0,
                began: at,
                lost: false,
            };
            let mut tx = Some(tx);
            let result = j.run(Target::Pair(0, 0), || {
                settle_one(&j, &link, (0, 0), Default::default(), &rx, &mut |s| {
                    // The reader reports its error or ends without one.
                    if matches!(s, SolidStep::Submitted { .. }) {
                        tx.take().unwrap().send(Err("Input lost".into())).unwrap();
                    } else if receipts == 0 {
                        tx.take();
                    }
                    Ok(())
                })
            });
            assert!(result.is_err());
            assert_eq!(load(&j.file).unwrap().is_some(), sent);
            assert_eq!(admit(&j.file).is_err(), sent);
        }
    }

    fn recovering(home: &Path) -> Result<Journal, GmmkError> {
        Journal::stopped(home, ProcessLock::acquire_file(&home.join("lease"))?)
    }

    fn standing_at(home: &Path) -> Result<Standing, GmmkError> {
        standing_in(home, || ProcessLock::acquire_file(&home.join("lease")))
    }

    /// One exact Solid that stops in the given way.
    fn stopped_solid(home: &Path, how: &str) {
        let j = client(home, true).unwrap();
        let end = [(4300, Some(PassiveReport::StatusEnd))];
        let result = solid_script(&j, (0, how == "sending"), &[], &end, &mut |s| {
            if matches!(s, SolidStep::Submitted { .. }) {
                // The record is unresolved, but its owner is still working.
                assert_eq!(standing_at(home).unwrap(), Standing::InUse);
                if how == "lost" {
                    j.note_connection_lost();
                }
                // What a killed process would leave behind.
                fs::copy(&j.file, home.join("copy")).unwrap();
                return Err("Stopped".into());
            }
            Ok(())
        });
        assert!(result.is_err() && j.unresolved());
        if how == "killed" {
            fs::copy(home.join("copy"), &j.file).unwrap();
        }
    }

    #[test]
    fn a_solid_stop_is_explained_and_released_only_with_evidence() {
        let _alone = no_spawning();
        for (how, stage, words) in [
            ("sending", SolidStage::Sending, "may not have reached"),
            ("lost", SolidStage::ConnectionLost, "connection was lost"),
            ("unconfirmed", SolidStage::NotConfirmed, "did not confirm"),
            ("killed", SolidStage::Open, "was processing"),
        ] {
            let tmp = tempfile::tempdir().unwrap();
            let home = tmp.path();
            assert_eq!(standing_at(home).unwrap(), Standing::Clear);
            stopped_solid(home, how);
            let before = fs::read(path(home)).unwrap();
            let record = load(&path(home)).unwrap().unwrap();
            assert_eq!((record.version, record.solid), (2, Some(stage)));
            let Standing::Stopped(stop) = standing_at(home).unwrap() else {
                panic!("{how}")
            };
            assert!(stop.recoverable && stop.reason.contains(words), "{stop:?}");
            // Every ordinary client stays out. Looking at it changes nothing.
            assert!(client(home, false).is_err() && client(home, true).is_err());
            let lease = recovering(home).unwrap();
            assert!(matches!(recovering(home), Err(GmmkError::DeviceBusy)));
            assert!(lease.run(Target::Pair(0, 0), || send(&lease, 7)).is_err());
            drop(lease);
            assert_eq!(fs::read(path(home)).unwrap(), before);
            assert!(client(home, true).is_err());

            let lease = recovering(home).unwrap();
            lease.release(crate::recovery::Evidence::fixture()).unwrap();
            assert!(lease.release(crate::recovery::Evidence::fixture()).is_err());
            drop(lease);
            let kept = path(home).with_file_name("342d-e3f0.stopped-1.json");
            let kept: serde_json::Value = serde_json::from_slice(&fs::read(kept).unwrap()).unwrap();
            let original: serde_json::Value = serde_json::from_slice(&before).unwrap();
            assert_eq!(kept["record"], original);
            assert_eq!(kept["recovery"]["fixture"], true);
            assert_eq!(standing_at(home).unwrap(), Standing::Clear);
            assert!(client(home, false).is_ok());
            assert!(recovering(home).is_err());

            // A second stop never replaces the first kept record.
            stopped_solid(home, "sending");
            let lease = recovering(home).unwrap();
            lease.release(crate::recovery::Evidence::fixture()).unwrap();
            drop(lease);
            for n in [1, 2] {
                assert!(path(home)
                    .with_file_name(format!("342d-e3f0.stopped-{n}.json"))
                    .is_file());
            }
            // The next settled save returns to a record every build can read.
            let j = client(home, true).unwrap();
            solid_session(&j, &[(4300, Some(PassiveReport::StatusEnd))], |_| Ok(())).unwrap();
            assert!(!j.unresolved());
            assert_eq!(load(&j.file).unwrap().unwrap().version, 1);
            assert!(!fs::read_to_string(&j.file).unwrap().contains("solid"));
        }
    }

    #[test]
    fn other_operations_and_altered_records_have_no_recovery() {
        let _alone = no_spawning();
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();
        assert!(recovering(home).is_err());
        let j = client(home, true).unwrap();
        assert!(j
            .run(Target::Pair(0, 0), || {
                send(&j, 7)?;
                send(&j, 8)?;
                Err::<(), _>("Stopped".into())
            })
            .is_err());
        drop(j);
        let Standing::Stopped(stop) = standing_at(home).unwrap() else {
            panic!()
        };
        assert!(!stop.recoverable);
        assert!(recovering(home).is_err() && client(home, true).is_err());

        // The mark is refused on anything but one Solid still unresolved.
        let file = path(home);
        let good = Record {
            solid: Some(SolidStage::Open),
            version: 2,
            ..load(&file).unwrap().unwrap()
        };
        store(&file, good).unwrap();
        assert!(recovering(home).is_ok());
        for bad in [
            Record { version: 1, ..good },
            Record {
                first_command: 8,
                ..good
            },
            Record {
                target: Target::Reset,
                first_command: 2,
                ..good
            },
            Record {
                phase: Phase::Completed,
                ..good
            },
            Record {
                phase: Phase::Recovered,
                version: 1,
                solid: None,
                ..good
            },
        ] {
            store(&file, bad).unwrap();
            assert!(recovering(home).is_err() && client(home, false).is_err());
            assert!(standing_at(home).is_err());
        }
    }

    #[test]
    fn a_failed_release_keeps_the_stop() {
        let _alone = no_spawning();
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();
        stopped_solid(home, "unconfirmed");
        let lease = recovering(home).unwrap();
        // The record changed while the person was reconnecting the keyboard.
        let record = load(&lease.file).unwrap().unwrap();
        store(
            &lease.file,
            Record {
                connection: record.connection ^ 1,
                ..record
            },
        )
        .unwrap();
        assert!(lease.release(crate::recovery::Evidence::fixture()).is_err());
        drop(lease);
        assert!(client(home, true).is_err());
        assert!(matches!(standing_at(home), Ok(Standing::Stopped(_))));
    }

    thread_local! {
        /// What happens at the next folder syncs.
        static FAULTS: std::cell::RefCell<Vec<Fault>> = const { std::cell::RefCell::new(vec![]) };
    }

    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Fault {
        No,
        Error,
        /// The error also stops every later change in that folder.
        ReadOnly,
    }

    fn read_only(dir: &Path, on: bool) {
        use std::os::unix::fs::PermissionsExt;
        let mode = if on { 0o500 } else { 0o700 };
        fs::set_permissions(dir, fs::Permissions::from_mode(mode)).unwrap();
    }

    pub(super) fn disk_fault(dir: &Path) -> io::Result<()> {
        let fault = FAULTS.with_borrow_mut(|f| (!f.is_empty()).then(|| f.remove(0)));
        match fault {
            None | Some(Fault::No) => return Ok(()),
            Some(Fault::Error) => (),
            Some(Fault::ReadOnly) => read_only(dir, true),
        }
        Err(io::Error::other("Fixture disk error"))
    }

    fn kept_records(home: &Path) -> usize {
        fs::read_dir(path(home).parent().unwrap())
            .unwrap()
            .filter(|e| {
                let name = e.as_ref().unwrap().file_name();
                name.to_string_lossy().contains(".stopped-")
            })
            .count()
    }

    #[test]
    fn a_disk_error_while_releasing_is_reported_as_what_the_disk_shows() {
        let _alone = no_spawning();
        // Folder syncs in order: archive, release, putting the stop back.
        use Fault::*;
        for (faults, unsure) in [
            (vec![Error], false),
            (vec![No, Error], false),
            (vec![No, Error, Error], true),
        ] {
            let tmp = tempfile::tempdir().unwrap();
            let home = tmp.path();
            stopped_solid(home, "unconfirmed");
            let before = fs::read(path(home)).unwrap();
            let lease = recovering(home).unwrap();
            FAULTS.set(faults.clone());
            let e = lease
                .release(crate::recovery::Evidence::fixture())
                .unwrap_err();
            assert!(FAULTS.take().is_empty(), "{faults:?}");
            assert!(e.contains("Access stays paused."), "{e}");
            assert_eq!(e.contains("power failure"), unsure, "{e}");
            // This handle cannot try again, and no client gets in.
            assert!(lease.release(crate::recovery::Evidence::fixture()).is_err());
            drop(lease);
            assert_eq!(fs::read(path(home)).unwrap(), before);
            assert!(matches!(standing_at(home), Ok(Standing::Stopped(_))));
            assert!(client(home, true).is_err() && client(home, false).is_err());
            assert_eq!(kept_records(home), 1);
            // A new recovery works and keeps both records.
            let lease = recovering(home).unwrap();
            lease.release(crate::recovery::Evidence::fixture()).unwrap();
            drop(lease);
            assert_eq!(kept_records(home), 2);
            assert_eq!(standing_at(home).unwrap(), Standing::Clear);
        }
    }

    #[test]
    fn a_release_that_cannot_be_withdrawn_is_not_called_paused() {
        let _alone = no_spawning();
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();
        stopped_solid(home, "unconfirmed");
        let lease = recovering(home).unwrap();
        FAULTS.set(vec![Fault::No, Fault::ReadOnly]);
        let e = lease
            .release(crate::recovery::Evidence::fixture())
            .unwrap_err();
        read_only(path(home).parent().unwrap(), false);
        assert!(e.contains("may be available now") && !e.contains("stays paused"));
        drop(lease);
        assert_eq!(standing_at(home).unwrap(), Standing::Clear);
        assert_eq!(kept_records(home), 1);
    }

    #[test]
    fn a_record_that_changed_meanwhile_is_not_released() {
        let _alone = no_spawning();
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();
        stopped_solid(home, "unconfirmed");
        let before = fs::read_to_string(path(home)).unwrap();
        let lease = recovering(home).unwrap();
        let mut other: Record = serde_json::from_str(&before).unwrap();
        other.connection ^= 1;
        fs::write(path(home), serde_json::to_vec(&other).unwrap()).unwrap();
        assert!(lease.release(crate::recovery::Evidence::fixture()).is_err());
        drop(lease);
        assert_eq!(kept_records(home), 0);
        assert!(load(&path(home)).unwrap() == Some(other));
        assert!(client(home, true).is_err());
    }

    /// The one exception to the general disk error test below. All reports had returned, and a
    /// shared Solid had settled as well. The end is on the disk and stays there,
    /// because the error also stops the return to the earlier record.
    #[test]
    fn an_end_that_reached_the_disk_counts_if_it_cannot_be_withdrawn() {
        let _alone = no_spawning();
        for (faults, admitted) in [
            (vec![Fault::No, Fault::No, Fault::ReadOnly], false),
            (vec![Fault::No, Fault::No, Fault::No, Fault::ReadOnly], true),
        ] {
            let tmp = tempfile::tempdir().unwrap();
            let home = tmp.path();
            let j = client(home, true).unwrap();
            FAULTS.set(faults);
            assert!(j
                .run(Target::Profile(1), || {
                    let mut payload = [0; 64];
                    payload[..2].copy_from_slice(&[4, 1]);
                    j.before_send(&payload).map_err(|e| e.to_string())?;
                    j.after_send().map_err(|e| e.to_string())
                })
                .is_err());
            assert!(j.healthy().is_err());
            read_only(path(home).parent().unwrap(), false);
            drop(j);
            let phase = load(&path(home)).unwrap().unwrap().phase;
            assert_eq!(phase == Phase::Completed, admitted);
            assert_eq!(client(home, true).is_ok(), admitted);
        }
    }

    #[test]
    fn an_interrupted_release_leaves_the_stop() {
        let _alone = no_spawning();
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();
        stopped_solid(home, "killed");
        let before = fs::read_to_string(path(home)).unwrap();
        // What an ended process can leave: an unnamed part of the archive, or
        // the complete archive without the release.
        let lease = recovering(home).unwrap();
        fs::write(path(home).with_file_name(".tmpPart"), "{").unwrap();
        lease
            .keep(
                lease.durable.get().unwrap(),
                crate::recovery::Evidence::fixture(),
            )
            .unwrap();
        drop(lease);
        assert!(matches!(standing_at(home), Ok(Standing::Stopped(_))));
        assert!(client(home, true).is_err());
        let kept = path(home).with_file_name("342d-e3f0.stopped-1.json");
        let kept: serde_json::Value = serde_json::from_slice(&fs::read(kept).unwrap()).unwrap();
        assert_eq!(kept["original_text"], before);
        recovering(home)
            .unwrap()
            .release(crate::recovery::Evidence::fixture())
            .unwrap();
        assert_eq!(kept_records(home), 2);
    }

    #[test]
    fn an_unconfirmed_completion_or_start_returns_to_the_confirmed_record() {
        let _alone = no_spawning();
        // Syncs of a first Solid: Prepared, Submitting, Submitted, Completed.
        // The lost start sent nothing, so it leaves no stop.
        for (faults, stopped) in [
            (vec![Fault::No, Fault::Error], false),
            (vec![Fault::No, Fault::No, Fault::No, Fault::Error], true),
        ] {
            let tmp = tempfile::tempdir().unwrap();
            let home = tmp.path();
            let j = client(home, true).unwrap();
            FAULTS.set(faults);
            assert!(
                solid_session(&j, &[(4300, Some(PassiveReport::StatusEnd))], |_| Ok(())).is_err()
            );
            assert!(FAULTS.take().is_empty());
            assert_eq!(j.unresolved(), stopped);
            drop(j);
            let standing = standing_at(home).unwrap();
            assert_eq!(matches!(standing, Standing::Stopped(_)), stopped);
            assert_eq!(client(home, true).is_err(), stopped);
        }
    }

    #[test]
    fn a_disk_error_never_admits_a_possibly_sent_change_of_any_operation() {
        let _alone = no_spawning();
        for (target, command) in [
            (Target::Pair(0, 0), 0x1a),
            (Target::Profile(1), 4),
            (Target::Pair(2, 1), 0x11),
            (Target::Switch(1, 2), 5),
            (Target::Calibration, 0x1c),
            (Target::Reset, 2),
            (Target::Visualization, 0x1b),
        ] {
            // Syncs in order: Prepared, Submitting, Submitted, Completed.
            for failing in 0..4 {
                let tmp = tempfile::tempdir().unwrap();
                let home = tmp.path();
                let j = client(home, true).unwrap();
                let mut payload = [0; 64];
                payload[0] = command;
                match target {
                    Target::Pair(p, l) if command == 0x1a => payload[1] = l << 4 | p,
                    Target::Profile(p) => payload[1] = p,
                    Target::Switch(p, l) => payload[1..3].copy_from_slice(&[p, l]),
                    _ => (),
                }
                let mut faults = vec![Fault::No; failing];
                faults.push(Fault::Error);
                FAULTS.set(faults);
                let mut sent = false;
                let result = j.run(target, || {
                    j.before_send(&payload).map_err(|e| e.to_string())?;
                    sent = true;
                    j.after_send().map_err(|e| e.to_string())?;
                    if let Target::Switch(p, l) = target {
                        observed(&j, p, l);
                    }
                    Ok(())
                });
                let case = format!("{target:?} {failing}");
                assert!(result.is_err() && FAULTS.take().is_empty(), "{case}");
                assert_eq!(sent, failing >= 2, "{case}");
                // This handle is finished either way.
                assert!(j.healthy().is_err(), "{case}");
                drop(j);
                for manual in [true, false] {
                    assert_eq!(client(home, manual).is_err(), sent, "{case}");
                }
                assert_eq!(
                    standing_at(home).unwrap() != Standing::Clear,
                    sent,
                    "{case}"
                );
            }
        }
    }

    #[test]
    fn a_record_is_bound_to_its_keyboard_and_connection() {
        // Published FNV-1a values. A changed fingerprint would orphan records.
        assert_eq!(tag("a"), 0xaf63dc4c8601ec8c);
        assert_eq!(connection_tag("foo", Path::new("bar")), 0x85944171f73967e8);
        let r = Recorded::fixture("a", Path::new("x"));
        assert!(r.same_device("a") && !r.same_device("b"));
        assert!(r.same_connection(Path::new("x")) && !r.same_connection(Path::new("y")));
        // The same connection name after a restart is another connection.
        let later = Recorded {
            boot: "later".into(),
            ..r
        };
        assert!(!later.same_connection(Path::new("x")));
    }

    fn solid() -> crate::solid::SharedSolid {
        crate::solid::SharedSolid::new([1, 2, 3], 40).unwrap()
    }

    #[test]
    fn exact_solid_requires_a_current_selector_and_cannot_substitute_any_byte() {
        let _alone = no_spawning();
        for wrong in 0..5 {
            let tmp = tempfile::tempdir().unwrap();
            let j = client(tmp.path(), true).unwrap();
            assert!(j
                .run(Target::Pair(0, 0), || {
                    match wrong {
                        0 => observed(&j, 1, 0),
                        1 => observed(&j, 0, 1),
                        2 => {
                            observed(&j, 0, 0);
                            j.begin_query().unwrap()
                        }
                        3 => j.capture_selector(&[0, 0x85, 0, 0]),
                        _ => {}
                    }
                    j.restrict_solid(solid().qualification(crate::VersionEvidence::Unobserved))
                        .map_err(|e| e.to_string())
                })
                .is_err());
            assert!(!j.file.exists());
        }
        for i in 0..64 {
            let tmp = tempfile::tempdir().unwrap();
            let j = client(tmp.path(), true).unwrap();
            observed(&j, 1, 2);
            let mut other = *solid().payload();
            other[i] ^= 1;
            assert!(j
                .run(Target::Pair(1, 2), || {
                    j.restrict_solid(solid().qualification(crate::VersionEvidence::Unobserved))
                        .unwrap();
                    j.before_send(&other).map_err(|e| e.to_string())
                })
                .is_err());
            assert!(!j.file.exists());
        }
    }

    #[test]
    fn one_report_ceiling_survives_accidentally_swallowed_errors() {
        let _alone = no_spawning();
        for follow in [None, Some(0), Some(7), Some(8), Some(0x51)] {
            let tmp = tempfile::tempdir().unwrap();
            let j = client(tmp.path(), true).unwrap();
            let result = j.run(Target::Pair(0, 1), || {
                observed(&j, 0, 1);
                j.restrict_solid(solid().qualification(crate::VersionEvidence::Unobserved))
                    .unwrap();
                // One payload, but host success could still finish it.
                assert!(!j.exact_solid());
                j.before_send(solid().payload()).unwrap();
                j.after_send().unwrap();
                if let Some(cmd) = follow {
                    if cmd == 0 {
                        assert!(j.begin_query().is_err());
                    } else {
                        let mut next = *solid().payload();
                        next[0] = cmd;
                        assert!(j.before_send(&next).is_err());
                    }
                }
                Ok(())
            });
            assert_eq!(result.is_ok(), follow.is_none());
            assert!(j.run(Target::Pair(0, 1), || send(&j, 7)).is_err());
            let expected = if follow.is_some() {
                Phase::Ambiguous
            } else {
                Phase::Completed
            };
            assert_eq!(load(&j.file).unwrap().unwrap().phase, expected);
            drop(j);
            // Inspect admission independently of transient lock contention with
            // concurrently spawning child fixtures.
            assert_eq!(admit(&path(tmp.path())).is_err(), follow.is_some());
        }
    }

    #[test]
    fn loss_of_witness_during_submission_stops_checks_and_completion() {
        let _alone = no_spawning();
        let tmp = tempfile::tempdir().unwrap();
        let j = client(tmp.path(), true).unwrap();
        assert!(j
            .run(Target::Pair(0, 0), || {
                send(&j, 7)?;
                fs::remove_file(j.file.with_extension("initialized")).unwrap();
                assert!(j.healthy().is_err());
                Ok(())
            })
            .is_err());
        assert_eq!(load(&j.file).unwrap().unwrap().phase, Phase::Submitted);
        drop(j);
        assert!(client(tmp.path(), false).is_err());
    }

    #[test]
    fn inability_to_advance_prepared_never_allows_an_unjournaled_followup() {
        let _alone = no_spawning();
        let tmp = tempfile::tempdir().unwrap();
        let j = client(tmp.path(), true).unwrap();
        assert!(j
            .run(Target::Pair(0, 0), || {
                // Cut between the durable intent and the first allowed transfer.
                j.transition(
                    Record {
                        version: 1,
                        device: j.device,
                        connection: j.connection,
                        target: Target::Pair(0, 0),
                        first_command: 7,
                        phase: Phase::Prepared,
                        selector_matched: false,
                        solid: None,
                    },
                    Phase::Prepared,
                )
                .unwrap();
                assert!(j.before_send(solid().payload()).is_err());
                Ok(())
            })
            .is_err());
        assert_eq!(load(&j.file).unwrap().unwrap().phase, Phase::Prepared);
    }
}
