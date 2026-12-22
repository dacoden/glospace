// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
//! Advisory transaction locks shared by cooperating GloSpace processes.
use crate::GmmkError;
use std::fs::{File, OpenOptions, TryLockError};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub fn runtime_directory() -> Result<PathBuf, GmmkError> {
    let base = std::env::var_os("XDG_RUNTIME_DIR")
        .filter(|value| PathBuf::from(value).is_absolute())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".cache")))
        .ok_or_else(|| GmmkError::Coordination("Neither XDG_RUNTIME_DIR nor HOME is set".into()))?;
    let directory = base.join("glospace");
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder
        .create(&directory)
        .map_err(|e| GmmkError::Coordination(e.to_string()))?;
    Ok(directory)
}

/// Released by closing the file, including on panic/process termination.
/// Never unlink a lock file: existing waiters may still refer to its inode.
pub struct ProcessLock {
    _file: File,
}

impl ProcessLock {
    fn named_path(name: &str) -> Result<PathBuf, GmmkError> {
        // Stable across processes/Rust versions. A collision only serializes two devices.
        let hash = name.bytes().fold(0xcbf29ce484222325u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3)
        });
        Ok(runtime_directory()?.join(format!("{hash:016x}.lock")))
    }

    pub fn acquire(name: &str) -> Result<Self, GmmkError> {
        Self::acquire_file(&Self::named_path(name)?)
    }

    pub fn acquire_file(path: &Path) -> Result<Self, GmmkError> {
        Self::acquire_file_with(path, || false)
    }

    /// Wait only for lock ownership, before opening hardware. Singleton,
    /// foreground-inhibitor, background and config locks remain nonblocking.
    pub(crate) fn acquire_manual_transaction(name: &str) -> Result<Self, GmmkError> {
        let path = Self::named_path(name)?;
        let deadline = Instant::now() + Duration::from_secs(1);
        Self::acquire_file_with(&path, || wait_for_next_attempt(deadline))
    }

    fn acquire_file_with(
        path: &Path,
        mut wait_on_busy: impl FnMut() -> bool,
    ) -> Result<Self, GmmkError> {
        let mut options = OpenOptions::new();
        options.read(true).write(true).create(true).truncate(false);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let file = options
            .open(path)
            .map_err(|e| GmmkError::Coordination(e.to_string()))?;
        loop {
            match file.try_lock() {
                Ok(()) => return Ok(Self { _file: file }),
                Err(TryLockError::WouldBlock) if wait_on_busy() => continue,
                Err(TryLockError::WouldBlock) => return Err(GmmkError::DeviceBusy),
                Err(TryLockError::Error(error)) => {
                    return Err(GmmkError::Coordination(error.to_string()))
                }
            }
        }
    }
}

fn wait_for_next_attempt(deadline: Instant) -> bool {
    let remaining = deadline.saturating_duration_since(Instant::now());
    if !remaining.is_zero() {
        std::thread::sleep(remaining.min(Duration::from_millis(25)));
    }
    Instant::now() < deadline
}

/// A process being spawned briefly shares every open lock of this one. Tests
/// that look at a lock's owner must not overlap with that.
#[cfg(test)]
pub(crate) mod spawning {
    use std::sync::{RwLock, RwLockReadGuard, RwLockWriteGuard};
    static SPAWNING: RwLock<()> = RwLock::new(());

    pub fn no_spawning() -> RwLockReadGuard<'static, ()> {
        SPAWNING.read().unwrap_or_else(|e| e.into_inner())
    }
    pub fn spawning() -> RwLockWriteGuard<'static, ()> {
        SPAWNING.write().unwrap_or_else(|e| e.into_inner())
    }
}

#[cfg(test)]
mod tests {
    use super::{spawning::no_spawning, *};
    use std::sync::mpsc;

    // Use independent open file descriptions, exactly as different clients do.
    // The channels order the failed probe and release without timing guesses.
    #[test]
    fn manual_contender_waits_for_release_then_excludes_other_clients() {
        let _alone = no_spawning();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("device.lock");
        let observer = ProcessLock::acquire_file(&path).unwrap();
        let (busy, first_probe) = mpsc::channel();
        let (resume, released) = mpsc::channel();
        std::thread::scope(|scope| {
            let path_ref = &path;
            let manual = scope.spawn(move || {
                ProcessLock::acquire_file_with(path_ref, || {
                    busy.send(()).unwrap();
                    released.recv_timeout(Duration::from_secs(5)).unwrap();
                    true
                })
            });
            first_probe.recv_timeout(Duration::from_secs(5)).unwrap();
            assert!(matches!(
                ProcessLock::acquire_file(&path),
                Err(GmmkError::DeviceBusy)
            ));
            drop(observer);
            resume.send(()).unwrap();
            let guard = manual.join().unwrap().unwrap();
            assert!(matches!(
                ProcessLock::acquire_file(&path),
                Err(GmmkError::DeviceBusy)
            ));
            drop(guard);
            assert!(ProcessLock::acquire_file(&path).is_ok());
        });
    }

    #[test]
    fn held_lock_expires_busy_and_open_errors_do_not_wait() {
        let _alone = no_spawning();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("device.lock");
        let owner = ProcessLock::acquire_file(&path).unwrap();
        let deadline = Instant::now() + Duration::from_millis(40);
        let result = ProcessLock::acquire_file_with(&path, || wait_for_next_attempt(deadline));
        assert!(matches!(result, Err(GmmkError::DeviceBusy)));
        assert!(Instant::now() >= deadline);
        assert!(matches!(
            ProcessLock::acquire_file(&path),
            Err(GmmkError::DeviceBusy)
        ));
        drop(owner);
        assert!(ProcessLock::acquire_file_with(&path, || panic!("free lock waited")).is_ok());
        assert!(matches!(
            ProcessLock::acquire_file_with(dir.path(), || panic!("open error waited")),
            Err(GmmkError::Coordination(_))
        ));
    }
}
