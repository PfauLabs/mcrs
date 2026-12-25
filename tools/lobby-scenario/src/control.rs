use std::io::{BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

use anyhow::{Context, bail};
use serde::{Deserialize, Serialize};

use crate::clock::Clock;
use crate::records::{EdgeLoad, ServerSeries};
use crate::scenario::ServerSetup;

const CLOCK_ROUNDS: usize = 50;
const REPLY_LIMIT: Duration = Duration::from_secs(120);

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Request {
    Hello,
    Clock,
    Load,
    Collect,
    Quit,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reply {
    Hello(Hello),
    Clock { now_us: u64 },
    Load { cpu_us: u64, edge: EdgeLoad },
    Series(Box<ServerSeries>),
    Bye,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Hello {
    pub game: SocketAddr,
    pub pid: u32,
    pub instrumented: bool,
    pub counts_allocations: bool,
    pub debug_build: bool,
    pub packet_kinds: Vec<String>,
    #[serde(default)]
    pub setup: Option<ServerSetup>,
}

pub struct ServerControl {
    reader: BufReader<TcpStream>,
    writer: TcpStream,
    offset_us: i64,
    pub clock_error_us: u64,
}

impl ServerControl {
    pub fn connect(address: SocketAddr, clock: Clock) -> anyhow::Result<Self> {
        let writer =
            TcpStream::connect(address).with_context(|| format!("no control port at {address}"))?;
        writer.set_nodelay(true)?;
        writer.set_read_timeout(Some(REPLY_LIMIT))?;
        let mut control = Self {
            reader: BufReader::new(writer.try_clone()?),
            writer,
            offset_us: 0,
            clock_error_us: u64::MAX,
        };
        for _ in 0..CLOCK_ROUNDS {
            let asked = clock.now();
            let Reply::Clock { now_us } = control.ask(&Request::Clock)? else {
                bail!("the server did not tell its clock");
            };
            let trip = clock.now().saturating_sub(asked);
            if trip / 2 < control.clock_error_us {
                control.clock_error_us = trip / 2;
                control.offset_us = (asked + trip / 2) as i64 - now_us as i64;
            }
        }
        Ok(control)
    }

    fn ask(&mut self, request: &Request) -> anyhow::Result<Reply> {
        let mut line = serde_json::to_string(request)?;
        line.push('\n');
        self.writer.write_all(line.as_bytes())?;
        let mut reply = String::new();
        if self.reader.read_line(&mut reply)? == 0 {
            bail!("the server closed the control connection");
        }
        Ok(serde_json::from_str(&reply)?)
    }

    pub fn hello(&mut self) -> anyhow::Result<Hello> {
        match self.ask(&Request::Hello)? {
            Reply::Hello(hello) => Ok(hello),
            other => bail!("the server answered a hello with {other:?}"),
        }
    }

    pub fn load(&mut self) -> anyhow::Result<(u64, EdgeLoad)> {
        match self.ask(&Request::Load)? {
            Reply::Load { cpu_us, edge } => Ok((cpu_us, edge)),
            other => bail!("the server answered a load request with {other:?}"),
        }
    }

    pub fn collect(&mut self) -> anyhow::Result<ServerSeries> {
        let Reply::Series(mut series) = self.ask(&Request::Collect)? else {
            bail!("the server did not send its records");
        };
        let offset = self.offset_us;
        let shift = |at_us: &mut u64| *at_us = at_us.saturating_add_signed(offset);
        for tick in &mut series.ticks {
            shift(&mut tick.start_us);
            shift(&mut tick.planned_us);
            shift(&mut tick.next_deadline_us);
            shift(&mut tick.end_us);
        }
        for row in &mut series.resources {
            shift(&mut row.at_us);
        }
        for row in &mut series.threads {
            shift(&mut row.at_us);
        }
        for row in &mut series.spans.totals {
            shift(&mut row.at_us);
        }
        for row in &mut series.spans.long {
            shift(&mut row.at_us);
        }
        Ok(*series)
    }

    pub fn quit(&mut self) -> anyhow::Result<()> {
        self.ask(&Request::Quit).map(|_| ())
    }
}
