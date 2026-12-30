use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

use crate::SaveError;

const FILE_NAME: &str = "session.lock";
const CONTENT: &[u8] = "\u{2603}".as_bytes();

#[derive(Debug)]
pub struct SaveLock {
    dir: PathBuf,
    kind: LockKind,
    file: File,
}

impl SaveLock {
    pub fn take(dir: &Path) -> Result<Self, SaveError> {
        let path = dir.join(FILE_NAME);
        let io = |source| SaveError::Io {
            path: path.clone(),
            source,
        };
        fs::create_dir_all(dir).map_err(io)?;
        let file = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(&path)
            .map_err(io)?;
        let mut lock = Self::locked(dir, file, LockKind::Exclusive)?;
        lock.file
            .write_all(CONTENT)
            .and_then(|()| lock.file.sync_all())
            .map_err(io)?;
        Ok(lock)
    }

    pub fn share(dir: &Path) -> Result<Option<Self>, SaveError> {
        let path = dir.join(FILE_NAME);
        match File::open(&path) {
            Ok(file) => Self::locked(dir, file, LockKind::Shared).map(Some),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(source) => Err(SaveError::Io { path, source }),
        }
    }

    fn locked(dir: &Path, file: File, kind: LockKind) -> Result<Self, SaveError> {
        match try_lock(&file, kind) {
            Ok(()) => Ok(Self {
                dir: dir.to_owned(),
                kind,
                file,
            }),
            Err(TryLockError::WouldBlock) => Err(SaveError::Locked {
                dir: dir.to_owned(),
            }),
            Err(TryLockError::Error(source)) => Err(SaveError::Io {
                path: dir.join(FILE_NAME),
                source,
            }),
        }
    }

    pub fn is_held(dir: &Path) -> Result<bool, SaveError> {
        let path = dir.join(FILE_NAME);
        let file = match OpenOptions::new().write(true).open(&path) {
            Ok(file) => file,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(false),
            Err(error) if error.kind() == ErrorKind::PermissionDenied => return Ok(true),
            Err(source) => return Err(SaveError::Io { path, source }),
        };
        is_locked(&file).map_err(|source| SaveError::Io { path, source })
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    #[must_use]
    pub fn is_exclusive(&self) -> bool {
        self.kind == LockKind::Exclusive
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LockKind {
    Exclusive,
    Shared,
}

#[cfg(target_os = "linux")]
fn try_lock(file: &File, kind: LockKind) -> Result<(), TryLockError> {
    use std::os::fd::AsRawFd;
    let lock_type = match kind {
        LockKind::Exclusive => libc::F_WRLCK,
        LockKind::Shared => libc::F_RDLCK,
    };
    let whole_file = whole_file(lock_type as libc::c_short);
    // SAFETY: the descriptor is open for the call, and `whole_file` is a valid `flock` that
    // outlives it.
    let result = unsafe { libc::fcntl(file.as_raw_fd(), libc::F_OFD_SETLK, &raw const whole_file) };
    if result == 0 {
        return Ok(());
    }
    let error = std::io::Error::last_os_error();
    match error.raw_os_error() {
        Some(libc::EAGAIN | libc::EACCES) => Err(TryLockError::WouldBlock),
        _ => Err(TryLockError::Error(error)),
    }
}

#[cfg(not(target_os = "linux"))]
fn try_lock(file: &File, kind: LockKind) -> Result<(), TryLockError> {
    match kind {
        LockKind::Exclusive => file.try_lock(),
        LockKind::Shared => file.try_lock_shared(),
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn whole_file(lock_type: libc::c_short) -> libc::flock {
    libc::flock {
        l_type: lock_type,
        l_whence: libc::SEEK_SET as libc::c_short,
        l_start: 0,
        l_len: 0,
        l_pid: 0,
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn is_locked(file: &File) -> std::io::Result<bool> {
    use std::os::fd::AsRawFd;
    #[cfg(target_os = "linux")]
    const QUERY: libc::c_int = libc::F_OFD_GETLK;
    #[cfg(target_os = "macos")]
    const QUERY: libc::c_int = libc::F_GETLK;
    let mut conflict = whole_file(libc::F_WRLCK as libc::c_short);
    // SAFETY: the descriptor is open for the call, and `conflict` is a valid `flock` that is
    // borrowed mutably for the whole call.
    let result = unsafe { libc::fcntl(file.as_raw_fd(), QUERY, &raw mut conflict) };
    if result != 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(conflict.l_type != libc::F_UNLCK as libc::c_short)
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn is_locked(file: &File) -> std::io::Result<bool> {
    match file.try_lock() {
        Ok(()) => Ok(false),
        Err(TryLockError::WouldBlock) => Ok(true),
        Err(TryLockError::Error(source)) => Err(source),
    }
}
