use std::fs::File;
use std::io;
use std::io::Write;
use std::os::windows::io::AsRawHandle;
use std::os::windows::io::FromRawHandle;
use std::os::windows::io::OwnedHandle;
use std::os::windows::io::RawHandle;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::path::PathBuf;
use std::process::Child;
use std::process::Command;
use std::process::Stdio;

use serde::Deserialize;
use serde::Serialize;
use windows_sys::Win32::Foundation::DUPLICATE_SAME_ACCESS;
use windows_sys::Win32::Foundation::DuplicateHandle;
use windows_sys::Win32::Foundation::FILETIME;
use windows_sys::Win32::Foundation::HANDLE_FLAG_INHERIT;
use windows_sys::Win32::Foundation::SetHandleInformation;
use windows_sys::Win32::Foundation::WAIT_TIMEOUT;
use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;
use windows_sys::Win32::System::Threading::GetCurrentProcess;
use windows_sys::Win32::System::Threading::GetProcessTimes;
use windows_sys::Win32::System::Threading::OpenProcess;
use windows_sys::Win32::System::Threading::PROCESS_DUP_HANDLE;
use windows_sys::Win32::System::Threading::PROCESS_QUERY_LIMITED_INFORMATION;
use windows_sys::Win32::System::Threading::PROCESS_SYNCHRONIZE;
use windows_sys::Win32::System::Threading::PROCESS_TERMINATE;
use windows_sys::Win32::System::Threading::TerminateProcess;
use windows_sys::Win32::System::Threading::WaitForSingleObject;

use crate::error::McpError;

pub const WATCHDOG: &str = "--watchdog";

#[derive(Debug, Serialize, Deserialize)]
pub struct Process {
    pub pid: u32,
    created: u64,
    input: usize,
}

impl Process {
    pub fn alive(&self) -> bool {
        self.open(PROCESS_SYNCHRONIZE).is_ok_and(|process| {
            // SAFETY: the process handle is open for the whole call.
            unsafe { WaitForSingleObject(process.as_raw_handle(), 0) == WAIT_TIMEOUT }
        })
    }

    pub fn open_input(&self, _dir: &Path) -> io::Result<File> {
        self.input()
    }

    pub fn ask_to_stop(&self, has_console: bool) {
        if !has_console {
            self.kill();
            return;
        }
        match self.input() {
            Ok(mut input) => {
                std::thread::spawn(move || writeln!(input, "stop"));
            }
            Err(error) => eprintln!("{error}"),
        }
    }

    pub fn kill(&self) {
        if let Ok(process) = self.open(PROCESS_TERMINATE) {
            // SAFETY: the process handle is open for the whole call.
            unsafe { TerminateProcess(process.as_raw_handle(), 1) };
        }
    }

    pub fn watched(&self, id: &str, _dir: &Path) -> String {
        id.to_owned()
    }

    fn input(&self) -> io::Result<File> {
        let process = self.open(PROCESS_DUP_HANDLE)?;
        let mut input: RawHandle = std::ptr::null_mut();
        // SAFETY: both process handles are open, and `input` outlives the call.
        let copied = unsafe {
            DuplicateHandle(
                process.as_raw_handle(),
                std::ptr::with_exposed_provenance_mut(self.input),
                GetCurrentProcess(),
                &raw mut input,
                0,
                0,
                DUPLICATE_SAME_ACCESS,
            )
        };
        if copied == 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: the call above made this handle for this process, and nothing else owns it.
        Ok(unsafe { File::from_raw_handle(input) })
    }

    fn open(&self, access: u32) -> io::Result<OwnedHandle> {
        let access = access | PROCESS_QUERY_LIMITED_INFORMATION;
        // SAFETY: the call takes plain integers and touches no memory of this process.
        let process = unsafe { OpenProcess(access, 0, self.pid) };
        if process.is_null() {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: the call above opened this handle, and nothing else owns it.
        let process = unsafe { OwnedHandle::from_raw_handle(process) };
        if created(process.as_raw_handle())? != self.created {
            return Err(io::ErrorKind::NotFound.into());
        }
        Ok(process)
    }
}

pub fn create_private_dir(path: &Path) -> io::Result<()> {
    std::fs::create_dir(path)
}

pub fn watchdog() -> Command {
    keep_own_streams();
    let program = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("mcrs_minecraft_mcp"));
    let mut command = Command::new(program);
    command
        .arg(WATCHDOG)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW);
    command
}

pub fn spawn(command: &mut Command, _dir: &Path) -> Result<(Child, Process), McpError> {
    keep_own_streams();
    let (reader, writer) = io::pipe().map_err(McpError::InputPipe)?;
    set_inherited(writer.as_raw_handle(), true).map_err(McpError::InputPipe)?;
    let child = command
        .stdin(reader)
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|source| McpError::Spawn {
            program: PathBuf::from(command.get_program()),
            source,
        })?;
    let process = Process {
        pid: child.id(),
        created: created(child.as_raw_handle()).map_err(McpError::InputPipe)?,
        input: writer.as_raw_handle().expose_provenance(),
    };
    Ok((child, process))
}

fn keep_own_streams() {
    for stream in [
        io::stdin().as_raw_handle(),
        io::stdout().as_raw_handle(),
        io::stderr().as_raw_handle(),
    ] {
        let _ = set_inherited(stream, false);
    }
}

fn set_inherited(handle: RawHandle, inherited: bool) -> io::Result<()> {
    let flag = if inherited { HANDLE_FLAG_INHERIT } else { 0 };
    // SAFETY: the call changes a flag of the handle and touches no memory of this process.
    match unsafe { SetHandleInformation(handle, HANDLE_FLAG_INHERIT, flag) } {
        0 => Err(io::Error::last_os_error()),
        _ => Ok(()),
    }
}

fn created(process: RawHandle) -> io::Result<u64> {
    let zero = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    let [mut created, mut exited, mut kernel, mut user] = [zero; 4];
    // SAFETY: the process handle is open, and the four times outlive the call.
    let read = unsafe {
        GetProcessTimes(
            process,
            &raw mut created,
            &raw mut exited,
            &raw mut kernel,
            &raw mut user,
        )
    };
    if read == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(u64::from(created.dwHighDateTime) << 32 | u64::from(created.dwLowDateTime))
}
