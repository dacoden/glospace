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
    home.join(".local/state/glospace/342d-e3f0.json")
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
    if record.version != 1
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
        None | Some(Phase::Prepared | Phase::Completed) => Ok(state),
        _ => Err(error(STOP)),
    }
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
        _ => "In progress or quarantined. Do not retry or remove the record.",
    };
    Ok(format!(
        "342d:e3f0 · {:?} · {:?} (zero-based) · first command {:02x}. {detail}",
        r.phase, r.target, r.first_command
    ))
}

fn store(file: &Path, record: Record) -> io::Result<()> {
    let dir = file.parent().unwrap();
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    tmp.write_all(&serde_json::to_vec(&record)?)?;
    tmp.as_file().sync_all()?;
    tmp.persist(file).map_err(|e| e.error)?;
    File::open(dir)?.sync_all()
}

// Diagnostic correlation only. Admission never depends on hash equality.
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
        let boot = fs::read_to_string("/proc/sys/kernel/random/boot_id").map_err(error)?;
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
        let state_lock = match File::open(dir) {
            Ok(f) => {
                if !fs::symlink_metadata(dir).map_err(error)?.is_dir() {
                    return Err(error("Unsafe keyboard state directory"));
                }
                f.try_lock().map_err(|e| match e {
                    fs::TryLockError::WouldBlock => GmmkError::DeviceBusy,
                    fs::TryLockError::Error(e) => error(e),
                })?;
                Some(f)
            }
            Err(e) if !writable && e.kind() == io::ErrorKind::NotFound => None,
            Err(e) => return Err(error(e)),
        };
        let (durable, established) = admit(&file)?;
        Ok(Self {
            file,
            device: tag(identity),
            connection: tag(connection),
            writable,
            target: Cell::new(None),
            record: Cell::new(None),
            poisoned: Cell::new(false),
            last_selector: Cell::new(None),
            solid: Cell::new(None),
            unsettled: Cell::new(false),
            _domain: lock,
            state_lock,
            durable: Cell::new(durable),
            marker_required: Cell::new(established),
        })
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
        record.phase = phase;
        store(&self.file, record)
            .inspect_err(|_| self.poison())
            .map_err(error)?;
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

    fn child(root: &Path, stage: &str) -> i32 {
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
                assert_eq!(window.advance(t + ms(1000), None), SaveDecision::Submit);
                j.before_send(solid().payload()).unwrap();
                j.after_send().unwrap();
                window.submitted(t + ms(2000), t + ms(2000));
                for r in reports {
                    let _ = window.advance(t + ms(2100), Some(r));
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

    fn solid() -> crate::solid::SharedSolid {
        crate::solid::SharedSolid::new([1, 2, 3], 40).unwrap()
    }

    #[test]
    fn exact_solid_requires_a_current_selector_and_cannot_substitute_any_byte() {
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
        for follow in [None, Some(0), Some(7), Some(8), Some(0x51)] {
            let tmp = tempfile::tempdir().unwrap();
            let j = client(tmp.path(), true).unwrap();
            let result = j.run(Target::Pair(0, 1), || {
                observed(&j, 0, 1);
                j.restrict_solid(solid().qualification(crate::VersionEvidence::Unobserved))
                    .unwrap();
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
