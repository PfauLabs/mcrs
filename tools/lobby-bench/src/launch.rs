use std::io::{BufRead, BufReader};
use std::net::{IpAddr, SocketAddr};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

use anyhow::{Context, bail};

use mcrs_minecraft_lobby_scenario::ServerSetup;
use mcrs_minecraft_lobby_server::CONTROL_PREFIX;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Profiler {
    None,
    Samply,
    Perf,
}

impl Profiler {
    pub(crate) fn parse(name: &str) -> anyhow::Result<Self> {
        Ok(match name {
            "samply" => Self::Samply,
            "perf" => Self::Perf,
            other => bail!("no profiler {other}; the profilers are samply and perf"),
        })
    }

    fn command(self, server: &Path, out: &Path) -> Command {
        match self {
            Self::None => Command::new(server),
            Self::Samply => {
                let mut command = Command::new("samply");
                command
                    .args(["record", "--save-only", "--rate", "1000", "-o"])
                    .arg(out.join("server-profile.json.gz"))
                    .arg("--")
                    .arg(server);
                command
            }
            Self::Perf => {
                let mut command = Command::new("perf");
                command
                    .args(["record", "-F", "999", "--call-graph", "fp", "-o"])
                    .arg(out.join("server-perf.data"))
                    .arg("--")
                    .arg(server);
                command
            }
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Launch {
    pub(crate) server: PathBuf,
    pub(crate) bind: SocketAddr,
    pub(crate) proxies: Vec<IpAddr>,
    pub(crate) profiler: Profiler,
}

pub(crate) struct Launched {
    pub(crate) control: SocketAddr,
    child: Child,
}

impl Launch {
    pub(crate) fn start(&self, setup: &ServerSetup, out: &Path) -> anyhow::Result<Launched> {
        let setup_file = out.join("server.json");
        std::fs::write(&setup_file, serde_json::to_string_pretty(setup)?)?;
        let mut command = self.profiler.command(&self.server, out);
        command
            .arg("server")
            .arg("--setup")
            .arg(&setup_file)
            .arg("--bind")
            .arg(self.bind.to_string());
        for proxy in &self.proxies {
            command.arg("--proxy").arg(proxy.to_string());
        }
        let log = std::fs::File::create(out.join("server.log"))?;
        let mut child = command
            .stdout(Stdio::piped())
            .stderr(log)
            .spawn()
            .context("the server did not start")?;
        let output = child.stdout.take().context("the server has no output")?;
        let control = BufReader::new(output)
            .lines()
            .map_while(Result::ok)
            .find_map(|line| line.strip_prefix(CONTROL_PREFIX)?.parse().ok());
        let Some(control) = control else {
            child.kill()?;
            bail!("the server ended before it opened its control port; see server.log");
        };
        Ok(Launched { control, child })
    }
}

impl Launched {
    pub(crate) fn wait(mut self) -> anyhow::Result<()> {
        self.child.wait()?;
        Ok(())
    }
}

impl Drop for Launched {
    fn drop(&mut self) {
        if matches!(self.child.try_wait(), Ok(None)) && self.child.kill().is_ok() {
            let _ = self.child.wait();
        }
    }
}
