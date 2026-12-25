use std::fs::File;
use std::io;
use std::io::Write;
use std::os::windows::ffi::OsStrExt;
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
use windows_sys::Win32::Foundation::ERROR_ACCESS_DENIED;
use windows_sys::Win32::Foundation::ERROR_INVALID_PARAMETER;
use windows_sys::Win32::Foundation::FILETIME;
use windows_sys::Win32::Foundation::HANDLE_FLAG_INHERIT;
use windows_sys::Win32::Foundation::LocalFree;
use windows_sys::Win32::Foundation::SetHandleInformation;
use windows_sys::Win32::Foundation::WAIT_TIMEOUT;
use windows_sys::Win32::Security::Authorization::ConvertStringSecurityDescriptorToSecurityDescriptorW;
use windows_sys::Win32::Security::Authorization::SDDL_REVISION_1;
use windows_sys::Win32::Security::PSECURITY_DESCRIPTOR;
use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
use windows_sys::Win32::Storage::FileSystem::CreateDirectoryW;
use windows_sys::Win32::System::Pipes::PIPE_NOWAIT;
use windows_sys::Win32::System::Pipes::SetNamedPipeHandleState;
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
use windows_sys::core::BOOL;
use windows_sys::core::PCWSTR;
use windows_sys::core::w;

use crate::error::McpError;

const RIGHTS_OF_A_PARENT: u32 = PROCESS_DUP_HANDLE
    | PROCESS_QUERY_LIMITED_INFORMATION
    | PROCESS_SYNCHRONIZE
    | PROCESS_TERMINATE;

const FULL_ACCESS_FOR_THE_OWNER_ONLY: PCWSTR = w!("D:P(A;OICI;FA;;;OW)");

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Process {
    pub pid: u32,
    created: u64,
    input: usize,
}

impl Process {
    pub fn alive(&self, _dir: &Path) -> bool {
        match self.open() {
            // SAFETY: the process handle is open for the whole call.
            Ok(process) => unsafe {
                WaitForSingleObject(process.as_raw_handle(), 0) == WAIT_TIMEOUT
            },
            Err(error) => error.kind() != io::ErrorKind::NotFound,
        }
    }

    pub fn open_input(&self, _dir: &Path) -> io::Result<File> {
        self.input()
    }

    pub fn ask_to_stop(&self, console_command: Option<&str>) -> io::Result<()> {
        match console_command {
            Some(line) => self.input()?.write_all(format!("{line}\n").as_bytes()),
            None => self.kill(),
        }
    }

    pub fn kill(&self) -> io::Result<()> {
        let process = self.open()?;
        // SAFETY: the process handle is open for the whole call.
        succeeded(unsafe { TerminateProcess(process.as_raw_handle(), 1) })
    }

    fn input(&self) -> io::Result<File> {
        let process = self.open()?;
        let mut input: RawHandle = std::ptr::null_mut();
        // SAFETY: both process handles are open, and `input` outlives the call.
        succeeded(unsafe {
            DuplicateHandle(
                process.as_raw_handle(),
                std::ptr::with_exposed_provenance_mut(self.input),
                GetCurrentProcess(),
                &raw mut input,
                0,
                0,
                DUPLICATE_SAME_ACCESS,
            )
        })?;
        // SAFETY: the call above made this handle for this process, and nothing else owns it.
        Ok(unsafe { File::from_raw_handle(input) })
    }

    fn open(&self) -> io::Result<OwnedHandle> {
        // SAFETY: the call takes plain integers and touches no memory of this process.
        let process = unsafe { OpenProcess(RIGHTS_OF_A_PARENT, 0, self.pid) };
        if process.is_null() {
            let error = io::Error::last_os_error();
            return Err(match error.raw_os_error().map(i32::cast_unsigned) {
                Some(ERROR_INVALID_PARAMETER | ERROR_ACCESS_DENIED) => {
                    io::ErrorKind::NotFound.into()
                }
                _ => error,
            });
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
    let path: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let mut descriptor: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
    // SAFETY: the text ends with a zero, and `descriptor` outlives the call.
    succeeded(unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            FULL_ACCESS_FOR_THE_OWNER_ONLY,
            SDDL_REVISION_1,
            &raw mut descriptor,
            std::ptr::null_mut(),
        )
    })?;
    let attributes = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: descriptor,
        bInheritHandle: 0,
    };
    // SAFETY: the path ends with a zero, and the attributes and their descriptor outlive the call.
    let created = succeeded(unsafe { CreateDirectoryW(path.as_ptr(), &raw const attributes) });
    // SAFETY: the conversion above allocated the descriptor, and nothing uses it after this call.
    unsafe { LocalFree(descriptor) };
    created
}

pub fn watchdog(program: &Path, flag: &str) -> Command {
    keep_own_streams();
    let mut command = Command::new(program);
    command
        .arg(flag)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW);
    command
}

pub fn spawn(mut command: Command, _dir: &Path) -> Result<(Child, Process), McpError> {
    keep_own_streams();
    let (reader, writer) = io::pipe().map_err(McpError::InputPipe)?;
    set_inherited(writer.as_raw_handle(), true).map_err(McpError::InputPipe)?;
    refuse_when_full(writer.as_raw_handle()).map_err(McpError::InputPipe)?;
    let mut child = command
        .stdin(reader)
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|source| McpError::Spawn {
            program: PathBuf::from(command.get_program()),
            source,
        })?;
    let created = match created(child.as_raw_handle()) {
        Ok(created) => created,
        Err(source) => {
            let _ = child.kill();
            return Err(McpError::ProcessTimes(source));
        }
    };
    let process = Process {
        pid: child.id(),
        created,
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
    succeeded(unsafe { SetHandleInformation(handle, HANDLE_FLAG_INHERIT, flag) })
}

fn refuse_when_full(pipe: RawHandle) -> io::Result<()> {
    let mode = PIPE_NOWAIT;
    // SAFETY: the pipe is open, and the mode outlives the call.
    succeeded(unsafe {
        SetNamedPipeHandleState(pipe, &raw const mode, std::ptr::null(), std::ptr::null())
    })
}

fn succeeded(result: BOOL) -> io::Result<()> {
    match result {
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
    succeeded(unsafe {
        GetProcessTimes(
            process,
            &raw mut created,
            &raw mut exited,
            &raw mut kernel,
            &raw mut user,
        )
    })?;
    Ok(u64::from(created.dwHighDateTime) << 32 | u64::from(created.dwLowDateTime))
}
