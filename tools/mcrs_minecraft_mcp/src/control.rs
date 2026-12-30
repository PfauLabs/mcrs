use std::io::BufRead;
use std::io::BufReader;
use std::io::Write;
#[cfg(unix)]
use std::os::unix::net::UnixStream;
#[cfg(windows)]
use std::os::windows::net::UnixStream;
use std::time::Duration;
use std::time::Instant;

use mcrs_minecraft_client_control::Meshing;
use mcrs_minecraft_client_control::Reply;
use mcrs_minecraft_client_control::Request;

use crate::error::McpError;
use crate::handle::Handle;
use crate::log_file;

const POLL: Duration = Duration::from_millis(200);

const SECONDS_PER_TICK: f64 = 0.05;

const SLOWEST_FRAME_SECONDS: f64 = 1.0 / 10.0;

pub struct Session<'a> {
    handle: &'a Handle,
    stream: BufReader<UnixStream>,
}

pub fn exited(handle: &Handle) -> McpError {
    let tail = log_file::tail(&log_file::lines(&handle.log(), 0), None, 20);
    McpError::LogExited {
        id: handle.id.clone(),
        tail,
    }
}

impl<'a> Session<'a> {
    pub fn open(handle: &'a Handle) -> Result<Self, McpError> {
        let path = handle
            .control
            .as_ref()
            .ok_or_else(|| McpError::NoControlSocket {
                id: handle.id.clone(),
            })?;
        if !handle.alive() {
            return Err(exited(handle));
        }
        let start = Instant::now();
        loop {
            match UnixStream::connect(path) {
                Ok(stream) => {
                    return Ok(Self {
                        handle,
                        stream: BufReader::new(stream),
                    });
                }
                Err(error) => {
                    let log = log_file::lines(&handle.log(), 0);
                    if let Some(line) = log.iter().find(|line| line.starts_with("--control")) {
                        return Err(McpError::ControlRefused {
                            id: handle.id.clone(),
                            line: line.clone(),
                        });
                    }
                    if !handle.alive() {
                        return Err(exited(handle));
                    }
                    if start.elapsed() >= Duration::from_secs(60) {
                        return Err(McpError::Connect {
                            path: path.clone(),
                            source: error,
                        });
                    }
                    std::thread::sleep(POLL);
                }
            }
        }
    }

    pub fn ask(&mut self, line: &str, timeout: Duration) -> Result<String, McpError> {
        let result = self.ask_inner(line, timeout);
        if result.is_err() && !self.handle.alive() {
            return Err(exited(self.handle));
        }
        result
    }

    fn ask_inner(&mut self, line: &str, timeout: Duration) -> Result<String, McpError> {
        let stream = self.stream.get_mut();
        stream
            .set_read_timeout(Some(timeout))
            .map_err(McpError::ControlIo)?;
        writeln!(stream, "{}", line.trim()).map_err(McpError::ControlIo)?;
        let mut reply = String::new();
        match self.stream.read_line(&mut reply) {
            Ok(0) => Err(McpError::ControlClosed),
            Ok(_) => Ok(reply.trim_end().to_owned()),
            Err(source) => Err(McpError::NoReply {
                line: line.to_owned(),
                source,
            }),
        }
    }
}

pub fn timeout_of(line: &str) -> Result<Duration, McpError> {
    let seconds = match Request::parse(line) {
        Ok(Request::Hold { ticks, .. } | Request::Attack { ticks }) => {
            f64::from(ticks) * SECONDS_PER_TICK
        }
        Ok(Request::Key { frames, .. }) => f64::from(frames) * SLOWEST_FRAME_SECONDS,
        Ok(Request::Type(text)) => text.chars().count() as f64 * 2.0 * SLOWEST_FRAME_SECONDS,
        _ => SECONDS_PER_TICK,
    };
    Duration::try_from_secs_f64(10.0 + seconds * 4.0).map_err(|source| McpError::NoTimeout {
        line: line.to_owned(),
        source,
    })
}

pub fn wait_until(
    handle: &Handle,
    request: &str,
    timeout: Duration,
    reached: fn(&Reply) -> bool,
) -> Result<String, McpError> {
    let mut session = Session::open(handle)?;
    let start = Instant::now();
    loop {
        if !handle.alive() {
            return Err(exited(handle));
        }
        let reply = session.ask(request, Duration::from_secs(10))?;
        let parsed: Reply = serde_json::from_str(&reply).map_err(McpError::ReplyJson)?;
        if reached(&parsed) {
            return Ok(reply);
        }
        if start.elapsed() > timeout {
            return Err(McpError::StateTimeout { reply });
        }
        std::thread::sleep(POLL);
    }
}

pub fn world_ready(reply: &Reply) -> bool {
    matches!(reply, Reply::Ready(ready) if ready.terrain && ready.meshing != Meshing::Pending)
}

pub fn on_ground(reply: &Reply) -> bool {
    matches!(reply, Reply::Player(player) if player.on_ground)
}
