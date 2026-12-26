use std::fs::DirBuilder;
use std::fs::File;
use std::fs::OpenOptions;
use std::io;
use std::io::Write;
use std::os::fd::AsRawFd;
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

const IGNORE_STOP_SIGNALS: &str = "trap '' INT TERM HUP; exec \"$0\" \"$@\"";

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Process {
    pub pid: u32,
}

impl Process {
    pub fn alive(&self, dir: &Path) -> bool {
        match input(dir) {
            Ok(_) => true,
            Err(error) => {
                error.raw_os_error() != Some(libc::ENXIO) && error.kind() != io::ErrorKind::NotFound
            }
        }
    }

    pub fn send_line(&self, dir: &Path, line: &str) -> io::Result<()> {
        let mut input = input(dir)?;
        let line = format!("{line}\n");
        // SAFETY: the FIFO is open, and the call touches no memory of this process.
        let limit = unsafe { libc::fpathconf(input.as_raw_fd(), libc::_PC_PIPE_BUF) };
        let limit = usize::try_from(limit).map_err(|_| io::Error::last_os_error())?;
        if line.len() > limit {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("a line has at most {limit} bytes with its end"),
            ));
        }
        input.write_all(line.as_bytes())
    }

    pub fn ask_to_stop(&self) -> io::Result<()> {
        signal_group(self.pid, libc::SIGTERM)
    }

    pub fn kill(&self) -> io::Result<()> {
        signal_group(self.pid, libc::SIGKILL)
    }
}

fn input(dir: &Path) -> io::Result<File> {
    OpenOptions::new()
        .write(true)
        .custom_flags(libc::O_NONBLOCK)
        .open(dir.join("stdin"))
}

pub fn create_private_dir(path: &Path) -> io::Result<()> {
    DirBuilder::new().mode(0o700).create(path)
}

pub fn watchdog(program: &Path, flag: &str) -> Command {
    let mut command = Command::new("/bin/sh");
    command
        .args(["-c", IGNORE_STOP_SIGNALS])
        .arg(program)
        .arg(flag)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0);
    command
}

pub fn spawn(mut command: Command, dir: &Path) -> Result<(Child, Process), McpError> {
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

fn signal_group(pid: u32, number: i32) -> io::Result<()> {
    let pid = i32::try_from(pid).map_err(io::Error::other)?;
    // SAFETY: kill takes plain integers and touches no memory of this process.
    match unsafe { libc::kill(-pid, number) } {
        0 => Ok(()),
        _ => Err(io::Error::last_os_error()),
    }
}
