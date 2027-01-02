use std::fs::File;
use std::io::ErrorKind;
use std::io::Write;
use std::net::SocketAddr;
use std::path::Path;
use std::path::PathBuf;
use std::process::ChildStdin;
use std::process::Command;
use std::time::Duration;
use std::time::Instant;

use serde::Deserialize;
use serde::Serialize;

use crate::error::McpError;
#[cfg(unix)]
use crate::unix_process as process;
#[cfg(windows)]
use crate::windows_process as process;

pub const WATCHDOG: &str = "--watchdog";

const LOG: &str = "log.txt";

const STOP_REQUESTED: &str = "stop_requested";

const STOP_GRACE: Duration = Duration::from_secs(60);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Server,
    Vanilla,
    Client,
}

impl Kind {
    fn prefix(self) -> &'static str {
        match self {
            Self::Server => "s",
            Self::Vanilla => "v",
            Self::Client => "c",
        }
    }
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Handle {
    pub id: String,
    pub kind: Kind,
    #[serde(flatten)]
    pub process: process::Process,
    #[serde(default)]
    pub address: Option<SocketAddr>,
    #[serde(default)]
    pub session: String,
    #[serde(default)]
    pub workdir: PathBuf,
    #[serde(default)]
    pub control: Option<PathBuf>,
}

pub struct RunDir {
    pub id: String,
}

pub struct Launch<'a> {
    pub kind: Kind,
    pub program: PathBuf,
    pub workdir: &'a Path,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    pub address: Option<SocketAddr>,
    pub control: Option<PathBuf>,
    pub run: &'a RunDir,
}

pub fn state_dir() -> PathBuf {
    std::env::temp_dir().join("mcrs_minecraft_mcp")
}

impl RunDir {
    pub fn create(kind: Kind) -> Result<Self, McpError> {
        let state = state_dir();
        std::fs::create_dir_all(&state).map_err(McpError::StateDir)?;
        for number in 1..100_000 {
            let id = format!("{}{number}", kind.prefix());
            match process::create_private_dir(&state.join(&id)) {
                Ok(()) => return Ok(Self { id }),
                Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
                Err(error) => return Err(McpError::StateDir(error)),
            }
        }
        Err(McpError::NoRunDir(state))
    }

    pub fn open(id: &str) -> Result<Self, McpError> {
        let run = Self { id: id.to_owned() };
        if run.log().is_file() {
            Ok(run)
        } else {
            Err(McpError::NoRun { id: run.id })
        }
    }

    pub fn path(&self) -> PathBuf {
        state_dir().join(&self.id)
    }

    pub fn log(&self) -> PathBuf {
        self.path().join(LOG)
    }
}

impl Handle {
    pub fn dir(&self) -> PathBuf {
        state_dir().join(&self.id)
    }

    pub fn log(&self) -> PathBuf {
        self.dir().join(LOG)
    }

    pub fn load(id: &str) -> Result<Self, McpError> {
        let path = state_dir().join(id).join("handle.json");
        let text =
            std::fs::read_to_string(&path).map_err(|_| McpError::NoHandle { id: id.to_owned() })?;
        serde_json::from_str(&text).map_err(|source| McpError::HandleFile { path, source })
    }

    pub fn all() -> Vec<Self> {
        let Ok(entries) = std::fs::read_dir(state_dir()) else {
            return Vec::new();
        };
        entries
            .filter_map(|entry| Self::load(&entry.ok()?.file_name().into_string().ok()?).ok())
            .collect()
    }

    pub fn age_s(&self) -> Option<u64> {
        let modified = std::fs::metadata(self.dir().join("handle.json"))
            .ok()?
            .modified();
        Some(modified.ok()?.elapsed().ok()?.as_secs())
    }

    pub fn forget(&self) -> Result<(), McpError> {
        remove_if_present(&self.dir().join("handle.json"))
    }

    pub fn alive(&self) -> bool {
        self.process.alive(&self.dir())
    }

    pub fn send(&self, line: &str) -> Result<(), McpError> {
        if !self.alive() {
            return Err(McpError::NotRunning {
                id: self.id.clone(),
            });
        }
        self.process
            .send_line(&self.dir(), line)
            .map_err(|source| McpError::NoInput {
                id: self.id.clone(),
                source,
            })
    }

    pub fn port(&self) -> Option<u16> {
        self.address.map(|address| address.port())
    }

    pub fn stop(&self) -> Result<String, McpError> {
        let outcome = self.terminate()?;
        if let Some(control) = &self.control {
            remove_if_present(control)?;
        }
        self.forget()?;
        Ok(outcome)
    }

    fn terminate(&self) -> Result<String, McpError> {
        if !self.alive() {
            return Ok("had exited".to_owned());
        }
        let marker = self.dir().join(STOP_REQUESTED);
        let asked = match File::create_new(&marker) {
            Err(error) if error.kind() == ErrorKind::AlreadyExists => Ok(()),
            _ => self.process.ask_to_stop(),
        };
        let unremoved = match &asked {
            Err(error) => remove_if_present(&marker)
                .map_err(|removal| format!("no stop request: {error}; {removal}"))
                .err(),
            Ok(()) => None,
        };
        let ended = self.wait_or_kill(asked);
        let Some(unremoved) = unremoved else {
            return ended;
        };
        Err(McpError::Stop(match ended {
            Ok(outcome) => format!("{outcome}; {unremoved}"),
            Err(error) => format!("{error}; {unremoved}"),
        }))
    }

    fn wait_or_kill(&self, asked: std::io::Result<()>) -> Result<String, McpError> {
        if asked.is_ok() && wait_until_dead(self, STOP_GRACE) {
            return Ok("stopped".to_owned());
        }
        let killed = self.process.kill();
        if !wait_until_dead(self, Duration::from_secs(2)) {
            let id = self.id.clone();
            return Err(match killed {
                Ok(()) => McpError::StillRunning { id },
                Err(source) => McpError::Kill { id, source },
            });
        }
        Ok(match (asked, killed) {
            (Ok(()), Ok(())) => "killed".to_owned(),
            (Err(error), Ok(())) => format!("killed, because it took no stop request: {error}"),
            (Ok(()), Err(_)) => "stopped".to_owned(),
            (Err(_), Err(_)) => "had exited".to_owned(),
        })
    }
}

fn remove_if_present(path: &Path) -> Result<(), McpError> {
    match std::fs::remove_file(path) {
        Err(source) if source.kind() != std::io::ErrorKind::NotFound => Err(McpError::Remove {
            path: path.to_path_buf(),
            source,
        }),
        _ => Ok(()),
    }
}

fn wait_until_dead(handle: &Handle, timeout: Duration) -> bool {
    let start = Instant::now();
    while handle.alive() {
        if start.elapsed() > timeout {
            return false;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    true
}

pub fn stop_when_input_ends() {
    let watched: Vec<Handle> = std::io::stdin()
        .lines()
        .map_while(Result::ok)
        .filter_map(|line| serde_json::from_str(&line).ok())
        .collect();
    std::thread::scope(|scope| {
        for handle in &watched {
            if Handle::load(&handle.id).is_ok_and(|recorded| recorded == *handle) {
                scope.spawn(|| handle.stop());
            }
        }
    });
}

pub struct Supervisor {
    pub workdir: PathBuf,
    session: String,
    watchdog: Option<ChildStdin>,
}

impl Supervisor {
    pub fn command_line(workdir: PathBuf, session: Option<String>) -> Self {
        Self {
            session: session.unwrap_or_else(|| workdir.display().to_string()),
            workdir,
            watchdog: None,
        }
    }

    pub fn serving(workdir: PathBuf) -> Result<Self, McpError> {
        let watchdog = std::env::current_exe()
            .and_then(|program| process::watchdog(&program, WATCHDOG).spawn())
            .map_err(McpError::WatchdogStart)?;
        Ok(Self {
            workdir,
            session: format!("mcp-{}", std::process::id()),
            watchdog: watchdog.stdin,
        })
    }

    pub fn owns(&self, handle: &Handle) -> bool {
        handle.session == self.session
    }

    pub fn spawn(&mut self, launch: Launch<'_>) -> Result<Handle, McpError> {
        let dir = launch.run.path();
        let log = File::create(launch.run.log()).map_err(McpError::RunLog)?;
        let log_err = log.try_clone().map_err(McpError::RunLog)?;
        let mut command = Command::new(&launch.program);
        command
            .args(&launch.args)
            .envs(launch.env.iter().map(|(key, value)| (key, value)))
            .current_dir(&dir)
            .stdout(log)
            .stderr(log_err);
        let (mut child, process) = process::spawn(command, &dir)?;
        let handle = Handle {
            id: launch.run.id.clone(),
            kind: launch.kind,
            process,
            address: launch.address,
            session: self.session.clone(),
            workdir: launch.workdir.to_owned(),
            control: launch.control,
        };
        let recorded = self.record(&handle);
        let id = handle.id.clone();
        std::thread::spawn(move || {
            if let Err(error) = child.wait() {
                eprintln!("the exit of {id} is unknown: {error}");
            }
        });
        match recorded.map_err(|record| (record, handle.stop())) {
            Ok(()) => Ok(handle),
            Err((record, Ok(_))) => Err(record),
            Err((record, Err(stop))) => Err(McpError::Unrecorded {
                record: Box::new(record),
                stop: Box::new(stop),
            }),
        }
    }

    fn record(&mut self, handle: &Handle) -> Result<(), McpError> {
        let text = serde_json::to_string(handle).map_err(McpError::HandleEncode)?;
        if let Some(watchdog) = &mut self.watchdog {
            writeln!(watchdog, "{text}").map_err(McpError::WatchdogWrite)?;
        }
        std::fs::write(handle.dir().join("handle.json"), text).map_err(McpError::HandleWrite)
    }
}
