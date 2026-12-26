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
use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
use windows_sys::Win32::Foundation::LocalFree;
use windows_sys::Win32::Foundation::SetHandleInformation;
use windows_sys::Win32::Foundation::WAIT_TIMEOUT;
use windows_sys::Win32::Security::Authorization::ConvertStringSecurityDescriptorToSecurityDescriptorW;
use windows_sys::Win32::Security::Authorization::SDDL_REVISION_1;
use windows_sys::Win32::Security::PSECURITY_DESCRIPTOR;
use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
use windows_sys::Win32::Storage::FileSystem::CreateDirectoryW;
use windows_sys::Win32::Storage::FileSystem::FILE_FLAG_FIRST_PIPE_INSTANCE;
use windows_sys::Win32::Storage::FileSystem::PIPE_ACCESS_OUTBOUND;
use windows_sys::Win32::System::Console::AttachConsole;
use windows_sys::Win32::System::Console::CTRL_BREAK_EVENT;
use windows_sys::Win32::System::Console::GenerateConsoleCtrlEvent;
use windows_sys::Win32::System::Pipes::CreateNamedPipeW;
use windows_sys::Win32::System::Pipes::PIPE_NOWAIT;
use windows_sys::Win32::System::Pipes::PIPE_READMODE_BYTE;
use windows_sys::Win32::System::Pipes::PIPE_REJECT_REMOTE_CLIENTS;
use windows_sys::Win32::System::Pipes::PIPE_TYPE_MESSAGE;
use windows_sys::Win32::System::Threading::CREATE_NEW_PROCESS_GROUP;
use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;
use windows_sys::Win32::System::Threading::DETACHED_PROCESS;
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

pub const INTERRUPT: &str = "--interrupt";

const INPUT_BYTES: u32 = 64 * 1024;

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

    pub fn send_line(&self, _dir: &Path, line: &str) -> io::Result<()> {
        self.input()?.write_all(format!("{line}\n").as_bytes())
    }

    pub fn ask_to_stop(&self) -> io::Result<()> {
        let pid_stays_taken = self.open()?;
        let interrupt = Command::new(std::env::current_exe()?)
            .arg(INTERRUPT)
            .arg(self.pid.to_string())
            .creation_flags(DETACHED_PROCESS)
            .output()?;
        drop(pid_stays_taken);
        if interrupt.status.success() {
            return Ok(());
        }
        let cause = String::from_utf8_lossy(&interrupt.stderr);
        Err(io::Error::other(cause.trim().to_owned()))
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

pub fn interrupt(pid: u32) -> io::Result<()> {
    // SAFETY: the calls take plain integers and touch no memory of this process.
    succeeded(unsafe { AttachConsole(pid) })?;
    // SAFETY: as above.
    succeeded(unsafe { GenerateConsoleCtrlEvent(CTRL_BREAK_EVENT, pid) })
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

pub fn spawn(mut command: Command, dir: &Path) -> Result<(Child, Process), McpError> {
    keep_own_streams();
    let (reader, writer) = message_pipe(dir).map_err(McpError::InputPipe)?;
    set_inherited(writer.as_raw_handle(), true).map_err(McpError::InputPipe)?;
    let mut child = command
        .stdin(reader)
        .creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP)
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

fn message_pipe(dir: &Path) -> io::Result<(File, File)> {
    let run = dir.file_name().unwrap_or_default().to_string_lossy();
    let name = format!(r"\\.\pipe\mcrs_minecraft_mcp-{}-{run}", std::process::id());
    let wide: Vec<u16> = name.encode_utf16().chain([0]).collect();
    // SAFETY: the name ends with a zero and outlives the call.
    let writer = unsafe {
        CreateNamedPipeW(
            wide.as_ptr(),
            PIPE_ACCESS_OUTBOUND | FILE_FLAG_FIRST_PIPE_INSTANCE,
            PIPE_TYPE_MESSAGE | PIPE_READMODE_BYTE | PIPE_NOWAIT | PIPE_REJECT_REMOTE_CLIENTS,
            1,
            INPUT_BYTES,
            0,
            0,
            std::ptr::null(),
        )
    };
    if writer == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the call above made this handle, and nothing else owns it.
    let writer = unsafe { File::from_raw_handle(writer) };
    Ok((File::open(name)?, writer))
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
