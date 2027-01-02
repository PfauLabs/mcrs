use std::io;
use std::io::BufRead;
use std::io::BufReader;
use std::io::Write;
use std::path::Path;
use std::process::Child;
use std::process::ChildStdin;
use std::process::Command;
use std::process::Stdio;
use std::sync::mpsc;
use std::sync::mpsc::Receiver;
use std::sync::mpsc::RecvTimeoutError;
use std::thread;
use std::time::Duration;
use std::time::Instant;

const START_LIMIT: Duration = Duration::from_secs(300);
const STARTED: &str = "Done (";

pub struct JavaServer {
    child: Child,
    input: ChildStdin,
    output: Receiver<String>,
}

impl JavaServer {
    pub fn start(jar: &Path, directory: &Path) -> io::Result<Self> {
        let mut child = Command::new("java")
            .args(["-Xmx2G", "-jar"])
            .arg(jar)
            .arg("nogui")
            .current_dir(directory)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()?;
        let missing = || io::Error::other("the server has no console");
        let input = child.stdin.take().ok_or_else(missing)?;
        let stdout = child.stdout.take().ok_or_else(missing)?;
        let (sender, output) = mpsc::channel();
        thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if sender.send(line).is_err() {
                    return;
                }
            }
        });
        let server = Self {
            child,
            input,
            output,
        };
        server.wait_until_started()?;
        Ok(server)
    }

    fn wait_until_started(&self) -> io::Result<()> {
        let deadline = Instant::now() + START_LIMIT;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let line = self.line_within(left).map_err(|error| {
                io::Error::other(format!("the server did not print `{STARTED}`: {error}"))
            })?;
            println!("server: {line}");
            if line.contains(STARTED) {
                return Ok(());
            }
        }
    }

    pub fn line_within(&self, limit: Duration) -> Result<String, RecvTimeoutError> {
        self.output.recv_timeout(limit)
    }

    pub fn echo(&self) {
        for line in self.output.try_iter() {
            println!("server: {line}");
        }
    }

    pub fn run(&mut self, command: &str) -> io::Result<()> {
        writeln!(self.input, "{command}")?;
        self.input.flush()
    }

    pub fn stop(&mut self) -> io::Result<()> {
        self.run("stop")?;
        self.child.wait()?;
        Ok(())
    }
}

impl Drop for JavaServer {
    fn drop(&mut self) {
        let _ = self.child.kill();
    }
}
