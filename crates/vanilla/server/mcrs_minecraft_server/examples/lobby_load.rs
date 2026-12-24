//! Loads a server like a lobby and reports what each player costs.
//!
//! ```text
//! cargo run --release -p mcrs_minecraft_server --example lobby_load -- [options]
//! ```
//!
//! Each step starts a fresh server, waits until its CPU time settles, samples it idle, joins N bots
//! over TCP, waits until every bot has its first position and the chunk traffic has settled, then
//! measures a steady window. The bots stand still until the traffic settles. In the window they
//! walk inside a radius around spawn, send plain chat, and a share of them leaves and rejoins.
//!
//! The idle window opens when the server used less than 5% of a core for 2 s in a row, because
//! the server spends about 2 s of CPU time on its startup. After 60 s without such a pause the
//! window opens anyway and the report says so. The same wait runs before the idle window of
//! `--address` with `--pid`.
//!
//! A join time starts at the first attempt of a join, so the retries after a refused attempt
//! count. Each refused attempt counts in `refused joins`, and the report prints each distinct
//! error text once with its count. The first joins and the rejoins of the steady window have
//! their own latency rows: `join ms` for the first joins, `rejoin ms` and `rejoins` for the
//! rejoins that the churn causes. The join window has its own CPU cores and KiB/s rows.
//!
//! `lost bots` counts the bots that did not join, that the server disconnected, or that did not
//! get back in after three attempts. A bot that leaves for the churn is not lost, but
//! `online (mean)` does not count it while it is away. A step that loses more than 5% of its bots
//! is INVALID.
//!
//! Each step prints its own table as soon as it ends, or its own JSON line. A step that fails
//! prints its error and the finished steps, and the process exits with an error. A bot and its
//! server connection need one open file each, in two processes. A step stops before it starts
//! when the soft limit of `ulimit -n` is below the bots plus a margin for the other files.
//!
//! The parent process runs the bots and starts itself again as the server, so the bots do not
//! count as server cost. The parent samples the CPU time and the resident memory of the server
//! process, and asks it for its tick durations through stdin. The embedded server does not
//! compress packets unless `--compression` asks for it. The embedded server ticks on the fixed
//! schedule of the real server, so a late tick does not move the ticks after it. A join time
//! ends at the receive time of the first position packet, not at the poll of the bot.
//!
//! Options, with their defaults:
//!
//! - `--bots 50,200,500`: the player count of each step.
//! - `--seconds 60`: the steady window.
//! - `--rate 20`: joins a second; `--storm` joins all bots at once.
//! - `--radius 24`: how far a bot walks from where it spawned, in blocks.
//! - `--chat 10`: seconds between the chat lines of a bot; 0 sends none.
//! - `--churn 5`: percent of the bots that leave and rejoin each minute.
//! - `--view 8`: the view distance the bots ask for.
//! - `--simulation N`: the simulation distance of every dimension; the server default otherwise.
//! - `--compression N`: the compression threshold of the server in bytes; off otherwise. The byte
//!   columns count the frames that the bot reads after it decompressed them, with their length
//!   prefix and without the compression header, so a compressed connection carries fewer bytes
//!   on the wire than the columns show.
//! - `--flat`: the flat world preset instead of the normal one.
//! - `--json`: print one JSON line for each step instead of its table.
//! - `--address host:port [--pid <pid>]`: drive a server that already runs. The tick columns are
//!   then n/a, and so are the CPU and memory columns without a pid.
//!
//! The bots chat without a signature, which an offline server accepts. A bot connects from
//! loopback, which the accept limit and the per-address join limits of the server exempt, so the
//! storm limits of a public server are not measured. The step lifts the player cap.
#![recursion_limit = "256"]

use std::io::{BufRead, BufReader, Write};
use std::net::SocketAddr;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use bevy_app::{App, PluginGroup};
use bevy_math::DVec3;
use mcrs_minecraft_engine_login::login::{JoinLimits, NetworkCompressionThreshold};
use mcrs_minecraft_engine_server::{BoundAddress, runner};
use mcrs_minecraft_engine_world::run_server_loop;
use mcrs_minecraft_protocol::{Bounded, VarInt, WritePacket};
use mcrs_minecraft_protocol_field::player::MessageSignature;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundChat;
use serde::{Deserialize, Serialize};
use tokio::runtime::Runtime;
use tokio::task::JoinSet;

use common::{Answered, TICK};

#[path = "common/mod.rs"]
mod common;

const WALK_BLOCKS_PER_TICK: f64 = 4.317 / 20.0;
const IDLE_SECONDS: u64 = 10;
const SETTLE_QUIET: Duration = Duration::from_secs(2);
const SETTLE_LIMIT: Duration = Duration::from_secs(120);
const CPU_QUIET: Duration = Duration::from_secs(2);
const CPU_QUIET_LIMIT: Duration = Duration::from_secs(60);
const CPU_QUIET_POLL: Duration = Duration::from_millis(500);
const CPU_QUIET_CORES: f64 = 0.05;
const FILE_MARGIN: usize = 64;
const JOIN_ATTEMPTS: u32 = 3;
const JOIN_TIMEOUT: Duration = Duration::from_secs(30);
const REJOIN_DELAY: Duration = Duration::from_secs(1);
const MAX_LOST_PERCENT: usize = 5;
const MAX_CHURN_PERCENT: f64 = 6000.0;
const REPLY_PREFIX: &str = "lobby-load ";

enum Role {
    Driver,
    Server,
}

struct Options {
    role: Role,
    bots: Vec<usize>,
    seconds: u64,
    rate: f64,
    storm: bool,
    radius: f64,
    chat: u64,
    churn: f64,
    view: u8,
    simulation: Option<u8>,
    compression: Option<i32>,
    flat: bool,
    json: bool,
    address: Option<SocketAddr>,
    pid: Option<u32>,
}

impl Options {
    fn parse() -> anyhow::Result<Self> {
        let mut options = Self {
            role: Role::Driver,
            bots: vec![50, 200, 500],
            seconds: 60,
            rate: 20.0,
            storm: false,
            radius: 24.0,
            chat: 10,
            churn: 5.0,
            view: 8,
            simulation: None,
            compression: None,
            flat: false,
            json: false,
            address: None,
            pid: None,
        };
        let mut args = std::env::args().skip(1);
        while let Some(flag) = args.next() {
            if flag == "--storm" {
                options.storm = true;
                continue;
            }
            if flag == "--flat" {
                options.flat = true;
                continue;
            }
            if flag == "--json" {
                options.json = true;
                continue;
            }
            let value = args
                .next()
                .ok_or_else(|| anyhow::anyhow!("{flag} needs a value"))?;
            match flag.as_str() {
                "--role" if value == "server" => options.role = Role::Server,
                "--bots" => {
                    options.bots = value.split(',').map(str::parse).collect::<Result<_, _>>()?;
                }
                "--seconds" => options.seconds = value.parse()?,
                "--rate" => options.rate = value.parse()?,
                "--radius" => options.radius = value.parse()?,
                "--chat" => options.chat = value.parse()?,
                "--churn" => options.churn = value.parse()?,
                "--view" => options.view = value.parse()?,
                "--simulation" => options.simulation = Some(value.parse()?),
                "--compression" => options.compression = Some(value.parse()?),
                "--address" => options.address = Some(value.parse()?),
                "--pid" => options.pid = Some(value.parse()?),
                other => anyhow::bail!("unknown option {other} {value}"),
            }
        }
        anyhow::ensure!(options.rate > 0.0, "--rate must be above 0");
        anyhow::ensure!(options.seconds > 0, "--seconds must be above 0");
        anyhow::ensure!(
            (0.0..=MAX_CHURN_PERCENT).contains(&options.churn),
            "--churn must be from 0 to {MAX_CHURN_PERCENT}"
        );
        anyhow::ensure!(
            options.bots.iter().all(|bots| *bots > 0),
            "--bots must be above 0"
        );
        Ok(options)
    }
}

fn main() -> anyhow::Result<()> {
    let options = Options::parse()?;
    match options.role {
        Role::Server => serve(&options),
        Role::Driver => drive(&options),
    }
}

enum Instruction {
    Begin,
    End,
    Quit,
}

fn serve(options: &Options) -> anyhow::Result<()> {
    let mut plugins = common::plugins();
    if let Some(threshold) = options.compression {
        plugins.network.compression_threshold = NetworkCompressionThreshold(threshold);
    }
    if options.flat {
        plugins.worlds.preset = "flat".to_owned();
    }
    plugins.network.join_limits = JoinLimits {
        max_players: u32::MAX,
        per_ip: None,
        join_rate: None,
    };
    let mut app = App::new();
    app.add_plugins(plugins.build());
    common::set_simulation_distance(&mut app, options.simulation);
    let address = app.world().resource::<BoundAddress>().0;

    let (send, commands) = mpsc::channel();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            let command = match line.trim() {
                "begin" => Instruction::Begin,
                "end" => Instruction::End,
                _ => Instruction::Quit,
            };
            if send.send(command).is_err() {
                return;
            }
        }
        if send.send(Instruction::Quit).is_err() {
            eprintln!("the server stopped before its driver");
        }
    });
    let server = mcrs_minecraft_engine_server::spawn_server_thread(app, move |app| {
        run_timed(app, commands);
    })?;
    println!("{REPLY_PREFIX}address {address}");
    server
        .join()
        .map_err(|_| anyhow::anyhow!("the server thread panicked"))?;
    std::process::exit(0);
}

fn run_timed(app: App, commands: mpsc::Receiver<Instruction>) {
    let mut started = Instant::now();
    let mut ticks: Vec<Duration> = Vec::new();
    run_server_loop(
        app,
        runner::DEFAULT_TPS,
        runner::between_ticks,
        move |app, deadline| {
            ticks.push(started.elapsed());
            runner::drain_until(app, deadline);
            while let Ok(command) = commands.try_recv() {
                match command {
                    Instruction::Begin => ticks.clear(),
                    Instruction::End => match serde_json::to_string(&tick_stats(&mut ticks)) {
                        Ok(stats) => println!("{REPLY_PREFIX}ticks {stats}"),
                        Err(error) => eprintln!("the tick times do not encode: {error}"),
                    },
                    Instruction::Quit => std::process::exit(0),
                }
            }
            started = Instant::now();
        },
    );
}

#[derive(Clone, Copy, Serialize, Deserialize)]
struct TickStats {
    n: usize,
    mean: f64,
    p50: f64,
    p99: f64,
    max: f64,
}

fn tick_stats(ticks: &mut [Duration]) -> TickStats {
    ticks.sort_unstable();
    let ms = |duration: Duration| duration.as_secs_f64() * 1e3;
    let at = |quantile: f64| {
        let index = (ticks.len().saturating_sub(1) as f64 * quantile).round() as usize;
        ticks.get(index).copied().map_or(0.0, ms)
    };
    let mean = if ticks.is_empty() {
        0.0
    } else {
        ticks.iter().copied().map(ms).sum::<f64>() / ticks.len() as f64
    };
    TickStats {
        n: ticks.len(),
        mean,
        p50: at(0.5),
        p99: at(0.99),
        max: ticks.last().copied().map_or(0.0, ms),
    }
}

struct ServerHandle {
    child: Option<Child>,
    stdin: Option<ChildStdin>,
    replies: mpsc::Receiver<String>,
    address: SocketAddr,
    pid: Option<u32>,
}

impl ServerHandle {
    fn start(options: &Options) -> anyhow::Result<Self> {
        let mut command = Command::new(std::env::current_exe()?);
        command.args(["--role", "server"]);
        if let Some(threshold) = options.compression {
            command.args(["--compression", &threshold.to_string()]);
        }
        if options.flat {
            command.arg("--flat");
        }
        if let Some(distance) = options.simulation {
            command.args(["--simulation", &distance.to_string()]);
        }
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| anyhow::anyhow!("the server has no stdout"))?;
        let stdin = child.stdin.take();
        let (send, replies) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if let Some(reply) = line.strip_prefix(REPLY_PREFIX)
                    && send.send(reply.to_owned()).is_err()
                {
                    return;
                }
            }
        });
        let pid = Some(child.id());
        let mut server = Self {
            child: Some(child),
            stdin,
            replies,
            address: SocketAddr::from(([127, 0, 0, 1], 0)),
            pid,
        };
        let reply = server.reply("address ", Duration::from_secs(300))?;
        server.address = reply.parse()?;
        Ok(server)
    }

    fn attach(address: SocketAddr, pid: Option<u32>) -> Self {
        let (_, replies) = mpsc::channel();
        Self {
            child: None,
            stdin: None,
            replies,
            address,
            pid,
        }
    }

    fn reply(&mut self, prefix: &str, limit: Duration) -> anyhow::Result<String> {
        let deadline = Instant::now() + limit;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let line = self.replies.recv_timeout(left)?;
            if let Some(rest) = line.strip_prefix(prefix) {
                return Ok(rest.to_owned());
            }
        }
    }

    fn send(&mut self, command: &str) -> anyhow::Result<()> {
        if let Some(stdin) = self.stdin.as_mut() {
            writeln!(stdin, "{command}")?;
            stdin.flush()?;
        }
        Ok(())
    }

    fn begin_window(&mut self) -> anyhow::Result<()> {
        self.send("begin")
    }

    fn end_window(&mut self) -> anyhow::Result<Option<TickStats>> {
        if self.child.is_none() {
            return Ok(None);
        }
        self.send("end")?;
        let reply = self.reply("ticks ", Duration::from_secs(30))?;
        Ok(Some(serde_json::from_str(&reply)?))
    }

    fn stop(mut self) -> anyhow::Result<()> {
        let asked = self.send("quit");
        drop(self.stdin.take());
        if let Some(mut child) = self.child.take() {
            child.wait()?;
        }
        asked
    }
}

#[derive(Clone, Copy)]
struct Usage {
    cpu: Duration,
    rss_kib: u64,
}

fn sample(pid: u32) -> anyhow::Result<Usage> {
    if cfg!(target_os = "linux") {
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat"))?;
        let ticks = stat
            .rsplit_once(')')
            .map_or("", |(_, fields)| fields)
            .split_whitespace()
            .skip(11)
            .take(2)
            .map(str::parse::<u64>)
            .sum::<Result<u64, _>>()?;
        let status = std::fs::read_to_string(format!("/proc/{pid}/status"))?;
        let rss = status
            .lines()
            .find_map(|line| line.strip_prefix("VmRSS:"))
            .and_then(|rest| rest.split_whitespace().next())
            .ok_or_else(|| anyhow::anyhow!("process {pid} states no resident memory"))?;
        return Ok(Usage {
            cpu: Duration::from_millis(ticks * 10),
            rss_kib: rss.parse()?,
        });
    }
    let output = Command::new("ps")
        .args(["-o", "cputime=,rss=", "-p", &pid.to_string()])
        .output()?;
    let text = String::from_utf8(output.stdout)?;
    let mut fields = text.split_whitespace();
    let (Some(cpu), Some(rss)) = (fields.next(), fields.next()) else {
        anyhow::bail!("ps states nothing about process {pid}");
    };
    let mut seconds = 0.0;
    for part in cpu.split(':') {
        seconds = seconds * 60.0 + part.parse::<f64>()?;
    }
    Ok(Usage {
        cpu: Duration::try_from_secs_f64(seconds)?,
        rss_kib: rss.parse()?,
    })
}

#[derive(Clone, Copy)]
struct Walk {
    view: u8,
    radius: f64,
    chat: u64,
}

struct Bot {
    join_micros: AtomicU64,
    leave: AtomicBool,
}

struct Shared {
    started: Instant,
    bots: Vec<Bot>,
    online: AtomicUsize,
    held: AtomicUsize,
    settled: AtomicUsize,
    refused: AtomicUsize,
    kicks: AtomicUsize,
    bytes: AtomicU64,
    columns: AtomicUsize,
    walking: AtomicBool,
    last_batch_millis: AtomicU64,
    errors: mpsc::Sender<String>,
    rejoins: mpsc::Sender<u64>,
}

impl Shared {
    fn first_position(&self, index: usize, began: Instant, at: Instant, initial: bool) {
        self.online.fetch_add(1, Ordering::Relaxed);
        let micros = u64::try_from(at.saturating_duration_since(began).as_micros())
            .unwrap_or(u64::MAX)
            .max(1);
        if !initial {
            if self.rejoins.send(micros).is_err() {
                eprintln!("the report stopped before a rejoin");
            }
            return;
        }
        if let Some(bot) = self.bots.get(index) {
            bot.join_micros.store(micros, Ordering::Relaxed);
        }
        self.held.fetch_add(1, Ordering::Relaxed);
        self.settled.fetch_add(1, Ordering::Relaxed);
    }

    fn refuse(&self, error: String) {
        self.refused.fetch_add(1, Ordering::Relaxed);
        if self.errors.send(error).is_err() {
            eprintln!("the report stopped before a refused join");
        }
    }

    fn lose(&self, home: Option<DVec3>, initial: bool) {
        self.kicks.fetch_add(1, Ordering::Relaxed);
        if home.is_some() {
            self.online.fetch_sub(1, Ordering::Relaxed);
            self.held.fetch_sub(1, Ordering::Relaxed);
        } else {
            self.give_up(initial);
        }
    }

    fn give_up(&self, initial: bool) {
        if initial {
            self.settled.fetch_add(1, Ordering::Relaxed);
        } else {
            self.held.fetch_sub(1, Ordering::Relaxed);
        }
    }

    fn leave_requested(&self, index: usize) -> bool {
        self.bots
            .get(index)
            .is_some_and(|bot| bot.leave.swap(false, Ordering::Relaxed))
    }

    fn batch(&self, columns: usize) {
        self.columns.fetch_add(columns, Ordering::Relaxed);
        self.last_batch_millis
            .store(self.millis(), Ordering::Relaxed);
    }

    fn millis(&self) -> u64 {
        u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX)
    }
}

struct Rng(u64);

impl Rng {
    fn unit(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
}

enum Exit {
    Left,
    Kicked,
}

async fn attempt(
    address: SocketAddr,
    index: usize,
    walk: Walk,
) -> anyhow::Result<mcrs_minecraft_network::RawConnection> {
    tokio::time::timeout(
        JOIN_TIMEOUT,
        common::join_bot(
            address,
            format!("b{:04x}_{index}", std::process::id() & 0xffff),
            walk.view,
        ),
    )
    .await
    .map_err(|_| anyhow::anyhow!("no first position within {} s", JOIN_TIMEOUT.as_secs()))?
}

async fn bot(address: SocketAddr, index: usize, walk: Walk, shared: &Shared) {
    let mut initial = true;
    loop {
        let began = Instant::now();
        let mut failures = 0;
        let connection = loop {
            match attempt(address, index, walk).await {
                Ok(connection) => break connection,
                Err(error) => {
                    shared.refuse(format!("{error:#}"));
                    failures += 1;
                    if failures >= JOIN_ATTEMPTS {
                        shared.give_up(initial);
                        return;
                    }
                    tokio::time::sleep(REJOIN_DELAY).await;
                }
            }
        };
        match session(connection, began, initial, index, walk, shared).await {
            Exit::Left => tokio::time::sleep(REJOIN_DELAY).await,
            Exit::Kicked => return,
        }
        initial = false;
    }
}

async fn session(
    mut connection: mcrs_minecraft_network::RawConnection,
    began: Instant,
    initial: bool,
    index: usize,
    walk: Walk,
    shared: &Shared,
) -> Exit {
    let mut rng = Rng((index as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15));
    let mut home: Option<DVec3> = None;
    let mut position = DVec3::ZERO;
    let mut heading = rng.unit() * std::f64::consts::TAU;
    let chat_ticks = walk.chat * 20;
    let mut sent = 0u64;
    let mut ticks = 0u64;
    let mut clock = tokio::time::interval(TICK);
    let exit = loop {
        clock.tick().await;
        ticks += 1;
        if home.is_some() && shared.leave_requested(index) {
            break Exit::Left;
        }
        let ended = loop {
            match connection.try_recv() {
                Ok(Some(packet)) => {
                    let length = VarInt(packet.id).written_size() + packet.payload.len();
                    let framed = length + VarInt(length as i32).written_size();
                    shared.bytes.fetch_add(framed as u64, Ordering::Relaxed);
                    match common::answer(&mut connection, &packet) {
                        Ok(Answered::Teleported(to)) => {
                            position = to;
                            if home.is_none() {
                                home = Some(to);
                                shared.first_position(index, began, packet.timestamp, initial);
                            }
                        }
                        Ok(Answered::Batch { columns }) => shared.batch(columns),
                        Ok(Answered::Alive | Answered::Other) => {}
                        Err(_) => break true,
                    }
                }
                Ok(None) => break false,
                Err(_) => break true,
            }
        };
        if ended {
            shared.lose(home, initial);
            return Exit::Kicked;
        }
        let Some(center) = home.filter(|_| shared.walking.load(Ordering::Relaxed)) else {
            if common::end_tick(&mut connection, None).is_err() {
                shared.lose(home, initial);
                return Exit::Kicked;
            }
            continue;
        };
        if position.distance(center) > walk.radius {
            let toward = (center.z - position.z).atan2(center.x - position.x);
            heading = toward + (rng.unit() - 0.5);
        } else if ticks.is_multiple_of(40) {
            heading += (rng.unit() - 0.5) * 1.6;
        }
        position += DVec3::new(heading.cos(), 0.0, heading.sin()) * WALK_BLOCKS_PER_TICK;
        if chat_ticks > 0 && (ticks + index as u64 * 7).is_multiple_of(chat_ticks) {
            sent += 1;
            let text = format!("hello from bot{index} number {sent}");
            let epoch = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |since| since.as_millis() as u64);
            connection.write_packet(&ServerboundChat {
                message: Bounded(&text),
                timestamp: epoch,
                salt: 0,
                signature: None,
                last_seen_messages: MessageSignature {
                    offset: VarInt(0),
                    acknowledged: [0; 3],
                    checksum: 0,
                },
            });
        }
        if common::end_tick(&mut connection, Some(position)).is_err() {
            shared.lose(home, initial);
            return Exit::Kicked;
        }
    };
    if home.is_some() {
        shared.online.fetch_sub(1, Ordering::Relaxed);
    }
    exit
}

struct Step {
    requested: usize,
    lost: usize,
    online_mean: f64,
    refused: usize,
    kicks: usize,
    columns: usize,
    latencies: Vec<u64>,
    rejoin_latencies: Vec<u64>,
    errors: Vec<(String, usize)>,
    settled: bool,
    idle_quiet: bool,
    join_cores: Option<f64>,
    join_bytes_per_second: f64,
    join_seconds: f64,
    join_ticks: Option<TickStats>,
    ticks: Option<TickStats>,
    idle_cores: Option<f64>,
    cores: Option<f64>,
    rss_idle_mib: Option<f64>,
    rss_steady_mib: Option<f64>,
    bytes_per_second: f64,
    seconds: f64,
}

#[derive(Serialize)]
struct Report {
    requested: usize,
    online: f64,
    lost: usize,
    refused: usize,
    kicks: usize,
    valid: bool,
    invalid_reason: Option<String>,
    settled: bool,
    idle_quiet: bool,
    errors: Vec<(String, usize)>,
    join_ms_p50: Option<f64>,
    join_ms_p99: Option<f64>,
    rejoins: usize,
    rejoin_ms_p50: Option<f64>,
    rejoin_ms_p99: Option<f64>,
    join_cores: Option<f64>,
    join_bytes_per_second: f64,
    join_seconds: f64,
    join_window_ticks: Option<TickStats>,
    steady_ticks: Option<TickStats>,
    idle_cores: Option<f64>,
    cores: Option<f64>,
    cpu_ms_per_player_second: Option<f64>,
    rss_idle_mib: Option<f64>,
    rss_steady_mib: Option<f64>,
    rss_kib_per_player: Option<f64>,
    bytes_per_second: f64,
    kib_per_second_per_player: Option<f64>,
    columns_per_player: Option<f64>,
    steady_seconds: f64,
}

impl Step {
    fn invalid_reason(&self) -> Option<String> {
        if self.lost * 100 <= self.requested * MAX_LOST_PERCENT {
            return None;
        }
        Some(format!(
            "the server lost {} of {} bots until the end of the steady window (mean online {:.1}), {} joins refused, {} kicks",
            self.lost, self.requested, self.online_mean, self.refused, self.kicks
        ))
    }

    fn per_player(&self, total: Option<f64>) -> Option<f64> {
        (self.online_mean > 0.0).then_some(total? / self.online_mean)
    }

    fn report(&self) -> Report {
        let invalid_reason = self.invalid_reason();
        let rss_growth = self
            .rss_steady_mib
            .zip(self.rss_idle_mib)
            .map(|(steady, idle)| (steady - idle) * 1024.0);
        Report {
            requested: self.requested,
            online: self.online_mean,
            lost: self.lost,
            refused: self.refused,
            kicks: self.kicks,
            valid: invalid_reason.is_none(),
            invalid_reason,
            settled: self.settled,
            idle_quiet: self.idle_quiet,
            errors: self.errors.clone(),
            join_ms_p50: quantile(&self.latencies, 0.5),
            join_ms_p99: quantile(&self.latencies, 0.99),
            rejoins: self.rejoin_latencies.len(),
            rejoin_ms_p50: quantile(&self.rejoin_latencies, 0.5),
            rejoin_ms_p99: quantile(&self.rejoin_latencies, 0.99),
            join_cores: self.join_cores,
            join_bytes_per_second: self.join_bytes_per_second,
            join_seconds: self.join_seconds,
            join_window_ticks: self.join_ticks,
            steady_ticks: self.ticks,
            idle_cores: self.idle_cores,
            cores: self.cores,
            cpu_ms_per_player_second: self.per_player(self.cores.map(|cores| cores * 1e3)),
            rss_idle_mib: self.rss_idle_mib,
            rss_steady_mib: self.rss_steady_mib,
            rss_kib_per_player: self.per_player(rss_growth),
            bytes_per_second: self.bytes_per_second,
            kib_per_second_per_player: self.per_player(Some(self.bytes_per_second / 1024.0)),
            columns_per_player: self.per_player(Some(self.columns as f64)),
            steady_seconds: self.seconds,
        }
    }
}

fn quantile(sorted: &[u64], quantile: f64) -> Option<f64> {
    let index = (sorted.len().checked_sub(1)? as f64 * quantile).round() as usize;
    sorted.get(index).map(|micros| *micros as f64 / 1e3)
}

fn open_file_limit() -> anyhow::Result<Option<usize>> {
    let output = Command::new("sh").args(["-c", "ulimit -n"]).output()?;
    let text = String::from_utf8(output.stdout)?;
    match text.trim() {
        "unlimited" => Ok(None),
        limit => Ok(Some(limit.parse()?)),
    }
}

fn check_open_files(bots: usize) -> anyhow::Result<()> {
    let Some(limit) = open_file_limit()? else {
        return Ok(());
    };
    let need = bots + FILE_MARGIN;
    anyhow::ensure!(
        limit >= need,
        "{bots} bots need about {need} open files in the bots and in the server, each in its own process, and the soft limit is {limit}; raise it with `ulimit -n {need}` and run again"
    );
    Ok(())
}

fn run_one(runtime: &Runtime, options: &Options, bots: usize) -> anyhow::Result<Report> {
    check_open_files(bots)?;
    let mut server = match options.address {
        Some(address) => ServerHandle::attach(address, options.pid),
        None => ServerHandle::start(options)?,
    };
    let step = run_step(runtime, &mut server, bots, options);
    let stopped = server.stop();
    let report = step?.report();
    stopped?;
    Ok(report)
}

fn drive(options: &Options) -> anyhow::Result<()> {
    let runtime = Runtime::new()?;
    let mut done: Vec<String> = Vec::new();
    for &bots in &options.bots {
        let report = match run_one(&runtime, options, bots) {
            Ok(report) => report,
            Err(error) => {
                let finished = if done.is_empty() {
                    "none".to_owned()
                } else {
                    done.join(", ")
                };
                eprintln!("step {bots} failed: {error:#}\nfinished steps (bots): {finished}");
                return Err(error.context(format!("step {bots} failed")));
            }
        };
        if options.json {
            println!("{}", serde_json::to_string(&report)?);
        } else {
            print_table(std::slice::from_ref(&report));
        }
        done.push(bots.to_string());
    }
    Ok(())
}

struct Collected {
    errors: mpsc::Receiver<String>,
    rejoins: mpsc::Receiver<u64>,
}

fn new_shared(bots: usize) -> (Shared, Collected) {
    let (errors, error_texts) = mpsc::channel();
    let (rejoins, rejoin_micros) = mpsc::channel();
    let shared = Shared {
        started: Instant::now(),
        bots: (0..bots)
            .map(|_| Bot {
                join_micros: AtomicU64::new(0),
                leave: AtomicBool::new(false),
            })
            .collect(),
        online: AtomicUsize::new(0),
        held: AtomicUsize::new(0),
        settled: AtomicUsize::new(0),
        refused: AtomicUsize::new(0),
        kicks: AtomicUsize::new(0),
        bytes: AtomicU64::new(0),
        columns: AtomicUsize::new(0),
        walking: AtomicBool::new(false),
        last_batch_millis: AtomicU64::new(0),
        errors,
        rejoins,
    };
    let collected = Collected {
        errors: error_texts,
        rejoins: rejoin_micros,
    };
    (shared, collected)
}

fn wait_cpu_quiet(pid: u32) -> anyhow::Result<bool> {
    let began = Instant::now();
    let mut last = (sample(pid)?, Instant::now());
    let mut quiet_since: Option<Instant> = None;
    while began.elapsed() < CPU_QUIET_LIMIT {
        std::thread::sleep(CPU_QUIET_POLL);
        let now = (sample(pid)?, Instant::now());
        let busy = cores(Some(last.0), Some(now.0), now.1 - last.1)
            .is_none_or(|used| used >= CPU_QUIET_CORES);
        last = now;
        if busy {
            quiet_since = None;
        } else if now.1 - *quiet_since.get_or_insert(now.1) >= CPU_QUIET {
            return Ok(true);
        }
    }
    Ok(false)
}

async fn settle(shared: &Shared, bots: usize) -> bool {
    let began = Instant::now();
    let mut poll = tokio::time::interval(Duration::from_millis(100));
    loop {
        poll.tick().await;
        let quiet = shared
            .millis()
            .saturating_sub(shared.last_batch_millis.load(Ordering::Relaxed));
        if shared.settled.load(Ordering::Relaxed) >= bots
            && quiet >= u64::try_from(SETTLE_QUIET.as_millis()).unwrap_or(u64::MAX)
        {
            return true;
        }
        if began.elapsed() >= SETTLE_LIMIT {
            return false;
        }
    }
}

struct Online {
    lost: usize,
    mean: f64,
}

async fn steady_window(shared: &Shared, bots: usize, options: &Options) -> Online {
    let held_at_start = shared.held.load(Ordering::Relaxed);
    let mut sum = 0usize;
    let mut owed = 0.0;
    let mut cursor = 0usize;
    let mut each_second = tokio::time::interval(Duration::from_secs(1));
    each_second.tick().await;
    for _ in 0..options.seconds {
        each_second.tick().await;
        sum += shared.online.load(Ordering::Relaxed);
        owed += options.churn / 100.0 * bots as f64 / 60.0;
        while owed >= 1.0 {
            owed -= 1.0;
            if let Some(bot) = shared.bots.get(cursor) {
                bot.leave.store(true, Ordering::Relaxed);
            }
            cursor = (cursor + 1) % bots;
        }
    }
    let held = held_at_start.min(shared.held.load(Ordering::Relaxed));
    Online {
        lost: bots.saturating_sub(held),
        mean: sum as f64 / options.seconds as f64,
    }
}

fn run_step(
    runtime: &Runtime,
    server: &mut ServerHandle,
    bots: usize,
    options: &Options,
) -> anyhow::Result<Step> {
    let pid = server.pid;
    let usage = || pid.map(sample).transpose();
    let to_mib = |usage: Usage| usage.rss_kib as f64 / 1024.0;
    let idle_quiet = match pid {
        Some(pid) => {
            eprintln!("{bots} bots: waiting for the server CPU time to settle");
            wait_cpu_quiet(pid)?
        }
        None => true,
    };
    eprintln!("{bots} bots: idle for {IDLE_SECONDS} s");
    server.begin_window()?;
    let idle_start = (usage()?, Instant::now());
    std::thread::sleep(Duration::from_secs(IDLE_SECONDS));
    let idle_end = usage()?;
    let idle_cores = cores(idle_start.0, idle_end, idle_start.1.elapsed());
    server.end_window()?;

    let (shared, collected) = new_shared(bots);
    let shared = Arc::new(shared);
    let walk = Walk {
        view: options.view,
        radius: options.radius,
        chat: options.chat,
    };
    eprintln!("{bots} bots: joining");
    server.begin_window()?;
    let join_usage = (usage()?, Instant::now());
    let join_bytes = shared.bytes.load(Ordering::Relaxed);
    let address = server.address;
    let mut tasks = JoinSet::new();
    let pace = Duration::try_from_secs_f64(1.0 / options.rate)?.max(Duration::from_micros(1));
    let settled = runtime.block_on(async {
        let mut pace = tokio::time::interval(pace);
        for index in 0..bots {
            let shared = shared.clone();
            tasks.spawn(async move { bot(address, index, walk, &shared).await });
            if !options.storm {
                pace.tick().await;
            }
        }
        settle(&shared, bots).await
    });
    let join_seconds = join_usage.1.elapsed();
    let join_end = usage()?;
    let join_bytes = shared.bytes.load(Ordering::Relaxed) - join_bytes;
    shared.walking.store(true, Ordering::Relaxed);
    let join_ticks = server.end_window()?;

    eprintln!("{bots} bots: steady for {} s", options.seconds);
    server.begin_window()?;
    let started = (usage()?, Instant::now());
    let bytes_before = shared.bytes.load(Ordering::Relaxed);
    let columns_before = shared.columns.load(Ordering::Relaxed);
    let online = runtime.block_on(steady_window(&shared, bots, options));
    let seconds = started.1.elapsed();
    let ended = usage()?;
    let bytes = shared.bytes.load(Ordering::Relaxed) - bytes_before;
    let columns = shared.columns.load(Ordering::Relaxed) - columns_before;
    let ticks = server.end_window()?;
    tasks.abort_all();

    let mut rejoin_latencies: Vec<u64> = collected.rejoins.try_iter().collect();
    rejoin_latencies.sort_unstable();
    let mut counts: Vec<(String, usize)> = Vec::new();
    for error in collected.errors.try_iter() {
        match counts.iter_mut().find(|(text, _)| *text == error) {
            Some((_, count)) => *count += 1,
            None => counts.push((error, 1)),
        }
    }
    let mut latencies: Vec<u64> = shared
        .bots
        .iter()
        .map(|bot| bot.join_micros.load(Ordering::Relaxed))
        .filter(|micros| *micros > 0)
        .collect();
    latencies.sort_unstable();
    Ok(Step {
        requested: bots,
        lost: online.lost,
        online_mean: online.mean,
        refused: shared.refused.load(Ordering::Relaxed),
        kicks: shared.kicks.load(Ordering::Relaxed),
        columns,
        latencies,
        rejoin_latencies,
        errors: counts,
        settled,
        idle_quiet,
        join_cores: cores(join_usage.0, join_end, join_seconds),
        join_bytes_per_second: join_bytes as f64 / join_seconds.as_secs_f64(),
        join_seconds: join_seconds.as_secs_f64(),
        join_ticks,
        ticks,
        idle_cores,
        cores: cores(started.0, ended, seconds),
        rss_idle_mib: idle_end.map(to_mib),
        rss_steady_mib: ended.map(to_mib),
        bytes_per_second: bytes as f64 / seconds.as_secs_f64(),
        seconds: seconds.as_secs_f64(),
    })
}

fn cores(from: Option<Usage>, to: Option<Usage>, wall: Duration) -> Option<f64> {
    let used = to?.cpu.checked_sub(from?.cpu)?;
    Some(used.as_secs_f64() / wall.as_secs_f64())
}

fn print_table(reports: &[Report]) {
    let mut rows: Vec<(&str, Vec<String>)> = Vec::new();
    let mut row = |name: &'static str, cell: &dyn Fn(&Report) -> String| {
        rows.push((name, reports.iter().map(cell).collect()));
    };
    let number = |value: Option<f64>, digits: usize| {
        value.map_or("n/a".to_owned(), |value| format!("{value:.digits$}"))
    };
    let tick = |report: &Report, field: fn(&TickStats) -> f64| {
        number(report.steady_ticks.as_ref().map(field), 2)
    };
    row("status", &|report| {
        if report.valid { "ok" } else { "INVALID" }.to_owned()
    });
    row("online (mean) / requested", &|report| {
        format!("{:.1} / {}", report.online, report.requested)
    });
    row("lost bots", &|report| report.lost.to_string());
    row("refused joins", &|report| report.refused.to_string());
    row("kicks", &|report| report.kicks.to_string());
    row("join ms p50", &|report| number(report.join_ms_p50, 0));
    row("join ms p99", &|report| number(report.join_ms_p99, 0));
    row("rejoins (window)", &|report| report.rejoins.to_string());
    row("rejoin ms p50", &|report| number(report.rejoin_ms_p50, 0));
    row("rejoin ms p99", &|report| number(report.rejoin_ms_p99, 0));
    row("cpu cores join", &|report| number(report.join_cores, 3));
    row("KiB/s join", &|report| {
        format!("{:.0}", report.join_bytes_per_second / 1024.0)
    });
    row("tick ms mean", &|report| tick(report, |ticks| ticks.mean));
    row("tick ms p50", &|report| tick(report, |ticks| ticks.p50));
    row("tick ms p99", &|report| tick(report, |ticks| ticks.p99));
    row("tick ms max", &|report| tick(report, |ticks| ticks.max));
    row("cpu cores idle", &|report| number(report.idle_cores, 3));
    row("cpu cores steady", &|report| number(report.cores, 3));
    row("cpu ms / player / s", &|report| {
        number(report.cpu_ms_per_player_second, 2)
    });
    row("rss idle MiB", &|report| number(report.rss_idle_mib, 0));
    row("rss steady MiB", &|report| number(report.rss_steady_mib, 0));
    row("rss KiB / player", &|report| {
        number(report.rss_kib_per_player, 0)
    });
    row("KiB/s to bots", &|report| {
        format!("{:.0}", report.bytes_per_second / 1024.0)
    });
    row("KiB/s / player", &|report| {
        number(report.kib_per_second_per_player, 2)
    });
    row("columns / player (window)", &|report| {
        number(report.columns_per_player, 1)
    });
    let width = rows.iter().map(|(name, _)| name.len()).max().unwrap_or(0);
    let mut line = format!("{:width$}", "bots");
    for report in reports {
        line.push_str(&format!(" | {:>14}", report.requested));
    }
    println!("{line}");
    for (name, cells) in rows {
        let mut line = format!("{name:width$}");
        for cell in cells {
            line.push_str(&format!(" | {cell:>14}"));
        }
        println!("{line}");
    }
    for report in reports {
        print_notes(report);
    }
}

fn print_notes(report: &Report) {
    if let Some(reason) = &report.invalid_reason {
        println!("INVALID step {}: {reason}", report.requested);
    }
    for (text, count) in &report.errors {
        println!("step {}: {count} refused joins: {text}", report.requested);
    }
    if !report.idle_quiet {
        println!(
            "step {}: the server CPU time did not settle within {} s; the idle cores include startup work",
            report.requested,
            CPU_QUIET_LIMIT.as_secs()
        );
    }
    if !report.settled {
        println!(
            "step {}: the join burst did not settle within {} s; the steady window may include join traffic",
            report.requested,
            SETTLE_LIMIT.as_secs()
        );
    }
    if let Some(ticks) = &report.join_window_ticks {
        println!(
            "step {}: join window ticks {}: mean {:.2} ms, p50 {:.2}, p99 {:.2}, max {:.2}",
            report.requested, ticks.n, ticks.mean, ticks.p50, ticks.p99, ticks.max
        );
    }
}
