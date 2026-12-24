use std::fs::File;
use std::io::Write;
use std::net::Ipv4Addr;
use std::net::TcpListener;
use std::net::UdpSocket;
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

const MAX_REFUSED_PORTS: u32 = 2000;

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

#[derive(Debug, Serialize, Deserialize)]
pub struct Handle {
    pub id: String,
    pub kind: Kind,
    #[serde(flatten)]
    pub process: process::Process,
    pub port: Option<u16>,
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
    pub port: Option<u16>,
    pub control: Option<PathBuf>,
    pub run: &'a RunDir,
}

pub fn state_dir() -> PathBuf {
    std::env::temp_dir().join("mcrs_minecraft_mcp")
}

pub fn free_port() -> Result<u16, McpError> {
    let mut refused = 0;
    loop {
        let listener = TcpListener::bind("127.0.0.1:0").map_err(McpError::PortProbe)?;
        let port = listener.local_addr().map_err(McpError::PortProbe)?.port();
        match UdpSocket::bind((Ipv4Addr::UNSPECIFIED, port)) {
            Ok(_) => return Ok(port),
            Err(error) if refused == MAX_REFUSED_PORTS => return Err(McpError::PortProbe(error)),
            Err(_) => refused += 1,
        }
    }
}

impl RunDir {
    pub fn create(kind: Kind) -> Result<Self, McpError> {
        let state = state_dir();
        std::fs::create_dir_all(&state).map_err(McpError::StateDir)?;
        for number in 1..100_000 {
            let id = format!("{}{number}", kind.prefix());
            if process::create_private_dir(&state.join(&id)).is_ok() {
                return Ok(Self { id });
            }
        }
        Err(McpError::NoRunDir(state))
    }

    pub fn path(&self) -> PathBuf {
        state_dir().join(&self.id)
    }
}

impl Handle {
    pub fn dir(&self) -> PathBuf {
        state_dir().join(&self.id)
    }

    pub fn log(&self) -> PathBuf {
        self.dir().join("log.txt")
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
        self.process.alive()
    }

    pub fn send(&self, line: &str) -> Result<(), McpError> {
        if !self.alive() {
            return Err(McpError::NotRunning {
                id: self.id.clone(),
            });
        }
        let mut stdin =
            self.process
                .open_input(&self.dir())
                .map_err(|source| McpError::NoInput {
                    id: self.id.clone(),
                    source,
                })?;
        writeln!(stdin, "{line}").map_err(McpError::InputWrite)
    }

    pub fn stop(&self) -> Result<&'static str, McpError> {
        let control = self
            .control
            .as_ref()
            .map_or(Ok(()), |control| remove_if_present(control));
        let forgotten = self.forget();
        let outcome = self.terminate();
        control?;
        forgotten?;
        Ok(outcome)
    }

    fn terminate(&self) -> &'static str {
        if !self.alive() {
            return "had exited";
        }
        self.process.ask_to_stop(self.kind != Kind::Client);
        if wait_until_dead(self, Duration::from_secs(10)) {
            return "stopped";
        }
        self.process.kill();
        wait_until_dead(self, Duration::from_secs(2));
        "killed"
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

#[cfg(windows)]
pub fn stop_when_input_ends() {
    let ids: Vec<String> = std::io::stdin().lines().map_while(Result::ok).collect();
    std::thread::scope(|scope| {
        for handle in ids.iter().filter_map(|id| Handle::load(id).ok()) {
            scope.spawn(move || handle.stop());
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
        let watchdog = process::watchdog()
            .spawn()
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
        let log = File::create(dir.join("log.txt")).map_err(McpError::RunLog)?;
        let log_err = log.try_clone().map_err(McpError::RunLog)?;
        let mut command = Command::new(&launch.program);
        command
            .args(&launch.args)
            .envs(launch.env.iter().map(|(key, value)| (key, value)))
            .current_dir(&dir)
            .stdout(log)
            .stderr(log_err);
        let (mut child, process) = process::spawn(&mut command, &dir)?;
        let handle = Handle {
            id: launch.run.id.clone(),
            kind: launch.kind,
            process,
            port: launch.port,
            session: self.session.clone(),
            workdir: launch.workdir.to_owned(),
            control: launch.control,
        };
        if let Some(watchdog) = &mut self.watchdog {
            writeln!(watchdog, "{}", handle.process.watched(&handle.id, &dir))
                .map_err(McpError::WatchdogWrite)?;
            std::thread::spawn(move || child.wait());
        }
        let text = serde_json::to_string(&handle).map_err(McpError::HandleEncode)?;
        std::fs::write(dir.join("handle.json"), text).map_err(McpError::HandleWrite)?;
        Ok(handle)
    }
}
