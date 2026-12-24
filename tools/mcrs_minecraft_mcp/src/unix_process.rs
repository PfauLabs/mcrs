use std::fs::DirBuilder;
use std::fs::File;
use std::fs::OpenOptions;
use std::io;
use std::os::unix::fs::DirBuilderExt;
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::path::PathBuf;
use std::process::Child;
use std::process::Command;
use std::process::Stdio;

use serde::Deserialize;
use serde::Serialize;

use crate::error::McpError;

const WATCHDOG: &str = "trap '' INT TERM HUP; while read run; do set -- \"$@\" \"$run\"; done; \
for run; do [ -e \"${run#* }/handle.json\" ] && kill -TERM -\"${run%% *}\"; done 2>/dev/null; sleep 5; \
for run; do [ -e \"${run#* }/handle.json\" ] && kill -KILL -\"${run%% *}\"; done 2>/dev/null";

#[derive(Debug, Serialize, Deserialize)]
pub struct Process {
    pub pid: u32,
}

impl Process {
    pub fn alive(&self) -> bool {
        signal(self.pid, 0) && !is_zombie(self.pid)
    }

    pub fn open_input(&self, dir: &Path) -> io::Result<File> {
        OpenOptions::new()
            .write(true)
            .custom_flags(libc::O_NONBLOCK)
            .open(dir.join("stdin"))
    }

    pub fn ask_to_stop(&self, _has_console: bool) {
        signal_group(self.pid, libc::SIGTERM);
    }

    pub fn kill(&self) {
        signal_group(self.pid, libc::SIGKILL);
    }

    pub fn watched(&self, _id: &str, dir: &Path) -> String {
        format!("{} {}", self.pid, dir.display())
    }
}

pub fn create_private_dir(path: &Path) -> io::Result<()> {
    DirBuilder::new().mode(0o700).create(path)
}

pub fn watchdog() -> Command {
    let mut command = Command::new("/bin/sh");
    command
        .args(["-c", WATCHDOG])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0);
    command
}

pub fn spawn(command: &mut Command, dir: &Path) -> Result<(Child, Process), McpError> {
    let stdin = dir.join("stdin");
    let made = Command::new("mkfifo").arg(&stdin).status();
    if !made.is_ok_and(|status| status.success()) {
        return Err(McpError::Mkfifo(stdin));
    }
    let input = OpenOptions::new()
        .read(true)
        .write(true)
        .open(&stdin)
        .map_err(|source| McpError::OpenFifo {
            path: stdin,
            source,
        })?;
    let child = command
        .stdin(input)
        .process_group(0)
        .spawn()
        .map_err(|source| McpError::Spawn {
            program: PathBuf::from(command.get_program()),
            source,
        })?;
    let pid = child.id();
    Ok((child, Process { pid }))
}

fn signal(pid: u32, signal: i32) -> bool {
    let Ok(pid) = i32::try_from(pid) else {
        return false;
    };
    // SAFETY: kill takes plain integers and touches no memory of this process.
    unsafe { libc::kill(pid, signal) == 0 }
}

#[cfg(target_os = "linux")]
fn is_zombie(pid: u32) -> bool {
    match std::fs::read_to_string(format!("/proc/{pid}/stat")) {
        Ok(stat) => proc_stat_is_dead(&stat),
        Err(error) => error.kind() == std::io::ErrorKind::NotFound,
    }
}

#[cfg(not(target_os = "linux"))]
fn is_zombie(_pid: u32) -> bool {
    false
}

#[cfg(target_os = "linux")]
fn proc_stat_is_dead(stat: &str) -> bool {
    stat.rsplit_once(')')
        .and_then(|(_, rest)| rest.trim_start().as_bytes().first().copied())
        .is_some_and(|state| matches!(state, b'Z' | b'X'))
}

fn signal_group(pid: u32, number: i32) {
    if let Ok(pid) = i32::try_from(pid) {
        // SAFETY: kill takes plain integers and touches no memory of this process.
        unsafe { libc::kill(-pid, number) };
    }
}
