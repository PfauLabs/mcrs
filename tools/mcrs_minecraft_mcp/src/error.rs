use std::io;
use std::path::PathBuf;
use std::time::TryFromFloatSecsError;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum McpError {
    #[error("the arguments do not read: {0}")]
    Arguments(serde_json::Error),
    #[error("{id} has no control socket")]
    NoControlSocket { id: String },
    #[error("{id} has no control socket: {line}")]
    ControlRefused { id: String, line: String },
    #[error("{}: {source}", path.display())]
    Connect { path: PathBuf, source: io::Error },
    #[error("{0}")]
    ControlIo(io::Error),
    #[error("the client closed the control socket")]
    ControlClosed,
    #[error("no reply to {line:?}: {source}")]
    NoReply { line: String, source: io::Error },
    #[error("no timeout for {line:?}: {source}")]
    NoTimeout {
        line: String,
        source: TryFromFloatSecsError,
    },
    #[error("{0}")]
    ReplyJson(serde_json::Error),
    #[error("timeout; last state: {reply}")]
    StateTimeout { reply: String },

    #[error("{0}")]
    PortProbe(io::Error),
    #[error("{0}")]
    StateDir(io::Error),
    #[error("no free run directory in {}", .0.display())]
    NoRunDir(PathBuf),
    #[error("no handle {id}")]
    NoHandle { id: String },
    #[error("{}: {source}", path.display())]
    HandleFile {
        path: PathBuf,
        source: serde_json::Error,
    },
    #[error("no run {id}")]
    NoRun { id: String },
    #[error("{id} is not running")]
    NotRunning { id: String },
    #[error("{id} takes no input: {source}")]
    NoInput { id: String, source: io::Error },
    #[error("{id} still runs: {source}")]
    Kill { id: String, source: io::Error },
    #[error("{id} still runs after the kill")]
    StillRunning { id: String },
    #[error("{0}")]
    Stop(String),
    #[error("{record}; {stop}")]
    Unrecorded {
        record: Box<McpError>,
        stop: Box<McpError>,
    },
    #[error("the watchdog did not start: {0}")]
    WatchdogStart(io::Error),
    #[cfg(windows)]
    #[error("the input pipe: {0}")]
    InputPipe(io::Error),
    #[cfg(windows)]
    #[error("the start time of the process: {0}")]
    ProcessTimes(io::Error),
    #[cfg(unix)]
    #[error("mkfifo {} failed", .0.display())]
    Mkfifo(PathBuf),
    #[cfg(unix)]
    #[error("{}: {source}", path.display())]
    OpenFifo { path: PathBuf, source: io::Error },
    #[error("{0}")]
    RunLog(io::Error),
    #[error("{}: {source}", program.display())]
    Spawn { program: PathBuf, source: io::Error },
    #[error("{0}")]
    WatchdogWrite(io::Error),
    #[error("{0}")]
    HandleEncode(serde_json::Error),
    #[error("{0}")]
    HandleWrite(io::Error),
    #[error("{} stays: {source}", path.display())]
    Remove { path: PathBuf, source: io::Error },

    #[error("unknown target {target}: use server or client")]
    UnknownTarget { target: String },
    #[error("{0}")]
    CargoSpawn(io::Error),
    #[error("{0}")]
    BuildFailed(String),
    #[error("{0}")]
    VanillaFetch(io::Error),
    #[error("the vanilla server jar is not available: {stderr}")]
    VanillaJarMissing { stderr: String },
    #[error("{0}")]
    RunFile(io::Error),
    #[error("no server kind {kind:?} here: use {}", crate::launch::SERVER_KINDS.join(" or "))]
    UnknownServerKind { kind: String },
    #[error("{id} is not a server")]
    NotAServer { id: String },

    #[error("{}: {source}", dir.display())]
    ScreenshotRequest { dir: PathBuf, source: io::Error },
    #[error("{id} exited")]
    ClientExited { id: String },
    #[error("no screenshot within 30 s; is the window drawn?")]
    NoScreenshot,

    #[error("{id} belongs to the session {session:?}; pass \"force\": true to stop it")]
    ForeignSession { id: String, session: String },
    #[error("unknown tool {name}")]
    UnknownTool { name: String },
    #[error("{0}")]
    Pattern(regex::Error),
    #[error("timeout; last lines:\n{}", .tail.join("\n"))]
    LogTimeout { tail: Vec<String> },
    #[error("{id} exited; last lines:\n{}", .tail.join("\n"))]
    LogExited { id: String, tail: Vec<String> },
}
