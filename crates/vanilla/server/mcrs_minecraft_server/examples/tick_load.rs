//! Loads the embedded server with bots over TCP and reports how long its ticks take.
//!
//! ```text
//! cargo run --release -p mcrs_minecraft_server --example tick_load -- <bots> <inline|thread|pool> [apart|together] [seconds] [dimensions] [thread|inline] [simulation]
//! ```
//!
//! `inline` ticks every world on the server thread, `thread` gives each world a thread
//! and `pool`, the default, runs the worlds on the stage pool. `thread|inline` places the muxer: on a thread of its own, the default, or inline on the server
//! thread. `simulation` is the simulation distance of every dimension, 10 by default. Below the
//! view distance of the bots, the view reaches past the hot area into cold space.
//!
//! The bots spread over the dimensions in turn: bot 0 in the overworld, bot 1 in the nether,
//! bot 2 in the end, and so on. The bots
//! keep walking from spawn, so the dimensions keep generating, lighting and sending columns.
//! `apart`, the default, gives each bot its own heading, so bots rarely see the same column;
//! `together` walks every bot of a dimension on one heading, so they all see the same columns.
//! Every bot moves to the same point first, so `together` is a crowd: each bot sees every other
//! bot of its dimension, and all of them keep producing entity moves. `dimensions` (1 to 3, 3 by
//! default) is the number of dimensions the bots spread over; 1 puts the whole crowd in the
//! overworld.
//! The tick report covers the ticks after the first third of the run; the column report covers
//! each bot over the whole run, by the dimension the bot ends up in.
#![recursion_limit = "256"]

use std::collections::HashMap;
use std::str::FromStr;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use bevy_app::{App, Last, Plugin, PluginGroup};
use bevy_ecs::entity::Entity;
use bevy_ecs::system::{Local, Query, Res};
use bevy_math::DVec3;
use mcrs_engine_link::Placement;
use mcrs_metrics::Label;
use mcrs_minecraft_engine_connection::BoundAddress;
use mcrs_minecraft_engine_connection::BridgeTelemetry;
use mcrs_minecraft_engine_dimension::{AddDimensionPlugins, DimensionLabel};
use mcrs_minecraft_engine_section::ColumnIndex;
use mcrs_minecraft_engine_server::runner;
use mcrs_minecraft_engine_world::WorldPlacement;
use mcrs_minecraft_protocol::WritePacket;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundChatCommand;
use mcrs_minecraft_wire::{Bounded, VarInt};

use common::{Answered, TICK};

#[path = "common/mod.rs"]
mod common;

const VIEW_DISTANCE: u8 = 8;
const BLOCKS_PER_TICK: f64 = 0.6;
const DIMENSIONS: [&str; 3] = [
    "minecraft:overworld",
    "minecraft:the_nether",
    "minecraft:the_end",
];

/// How the bots of a dimension spread out from spawn.
#[derive(Clone, Copy, Debug)]
enum Spread {
    Apart,
    Together,
}

impl FromStr for Spread {
    type Err = anyhow::Error;

    fn from_str(name: &str) -> anyhow::Result<Self> {
        match name {
            "apart" => Ok(Self::Apart),
            "together" => Ok(Self::Together),
            other => anyhow::bail!("unknown spread {other:?}, expected apart or together"),
        }
    }
}

fn parse_world_placement(name: &str) -> anyhow::Result<WorldPlacement> {
    match name {
        "inline" => Ok(WorldPlacement::Inline),
        "thread" => Ok(WorldPlacement::Thread),
        "pool" => Ok(WorldPlacement::Pool),
        other => anyhow::bail!("unknown placement {other:?}, expected inline, thread or pool"),
    }
}

fn parse_muxer_placement(name: &str) -> anyhow::Result<Placement> {
    match name {
        "inline" => Ok(Placement::Inline),
        "thread" => Ok(Placement::Thread),
        other => anyhow::bail!("unknown muxer placement {other:?}, expected inline or thread"),
    }
}

struct TickTimes {
    tick: Duration,
    between_ticks: Duration,
    drain: Duration,
    /// What the bridge handed to the connections up to the end of the tick.
    telemetry: BridgeTelemetry,
    /// The tile deltas handed to the muxer up to the end of the tick.
    /// The bytes of packet ids and bodies that each joined bot received during the tick.
    session_bytes: Vec<u64>,
}

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let bots: usize = args.get(1).map_or(Ok(30), |count| count.parse())?;
    let worlds = args.get(2).map_or(Ok(WorldPlacement::default()), |name| {
        parse_world_placement(name)
    })?;
    let spread: Spread = args.get(3).map_or(Ok(Spread::Apart), |name| name.parse())?;
    let seconds: u64 = args.get(4).map_or(Ok(40), |count| count.parse())?;
    let dimensions: usize = args.get(5).map_or(Ok(3), |count| count.parse())?;
    let muxer = args
        .get(6)
        .map_or(Ok(Placement::Thread), |name| parse_muxer_placement(name))?;
    let simulation: Option<u8> = args
        .get(7)
        .filter(|distance| *distance != "-")
        .map(|distance| distance.parse())
        .transpose()?;
    anyhow::ensure!(
        (1..=DIMENSIONS.len()).contains(&dimensions),
        "dimensions must be 1 to {}",
        DIMENSIONS.len()
    );

    let mut plugins = common::plugins();
    plugins.core.worlds = worlds;
    plugins.core.muxer = muxer;
    plugins.worlds.default_op_level = 2;
    let mut app = App::new();
    app.add_plugins(plugins.build());
    let (count, counted) = mpsc::channel();
    app.add_dimension_plugin(CountColumns(count));
    common::set_simulation_distance(&mut app, simulation);
    let address = app.world().resource::<BoundAddress>().0;

    let stop = Arc::new(AtomicBool::new(false));
    let (times_send, times_recv) = mpsc::channel();
    let server_stop = stop.clone();
    let started = Instant::now();
    let counts = Arc::new(Counts::new(bots, started));
    let server_counts = counts.clone();
    let server = mcrs_minecraft_engine_world::spawn_server_thread(app, move |app| {
        times_send
            .send(run_timed(app, &server_stop, &server_counts, &counted))
            .ok();
    })?;

    let runtime = tokio::runtime::Runtime::new()?;
    runtime.block_on(async {
        for index in 0..bots {
            let counts = counts.clone();
            tokio::spawn(async move {
                if let Err(error) = bot(address, index, spread, dimensions, &counts).await {
                    let after = started.elapsed().as_secs_f64();
                    eprintln!("bot{index} stopped after {after:.1} s: {error:#}");
                }
            });
        }
        tokio::time::sleep(Duration::from_secs(seconds)).await;
    });
    stop.store(true, Ordering::Relaxed);
    let (times, columns) = times_recv.recv()?;
    server
        .join()
        .map_err(|_| anyhow::anyhow!("the server thread panicked"))?;
    drop(runtime);

    let measured = times.get(times.len() / 3..).unwrap_or_default();
    println!(
        "{worlds:?}, muxer {muxer:?}, {spread:?}: {} of {bots} bots joined, {} columns received, {} ticks measured",
        counts.joined.load(Ordering::Relaxed),
        counts.columns.load(Ordering::Relaxed),
        measured.len()
    );
    report("tick", measured.iter().map(|times| times.tick));
    report(
        "between ticks",
        measured.iter().map(|times| times.between_ticks),
    );
    report("drain", measured.iter().map(|times| times.drain));
    report_traffic(measured);
    println!(
        "dimension columns: mean {:.0}, max {}",
        columns.iter().sum::<usize>() as f64 / columns.len().max(1) as f64,
        columns.iter().max().copied().unwrap_or(0),
    );
    counts.report(dimensions);
    Ok(())
}

/// Ticks between two counts of the columns the dimension worlds hold.
const COLUMN_SAMPLE_TICKS: usize = 20;

/// `run_server_loop`, timing the tick and the hand-over to the sockets after it, and adding up
/// the columns that the dimension worlds report.
fn run_timed(
    mut app: App,
    stop: &AtomicBool,
    counts: &Counts,
    counted: &mpsc::Receiver<(Entity, usize)>,
) -> (Vec<TickTimes>, Vec<usize>) {
    let mut held = HashMap::new();
    app.finish();
    app.cleanup();
    let mut times = Vec::new();
    let mut columns = Vec::new();
    let mut received = Vec::new();
    while !stop.load(Ordering::Relaxed) {
        let start = Instant::now();
        app.update();
        let between = Instant::now();
        runner::between_ticks(&mut app);
        let between_ticks = between.elapsed();
        let tick = start.elapsed();
        // The first step of `runner::drain_until`, timed alone. The waiting and the passes of
        // `PreGamePass` that follow it in `drain_until` are not timed.
        let drained = Instant::now();
        runner::drain(&mut app);
        let drain = drained.elapsed();
        runner::drain_until(&mut app, start + TICK);
        let telemetry = *app.world().resource::<BridgeTelemetry>();
        times.push(TickTimes {
            tick,
            between_ticks,
            drain,
            telemetry,
            session_bytes: counts.session_bytes(&mut received),
        });
        if times.len() % COLUMN_SAMPLE_TICKS == 0 {
            held.extend(counted.try_iter());
            columns.push(held.values().sum());
        }
    }
    (times, columns)
}

/// Reports the columns that a dimension world holds.
#[derive(Clone)]
struct CountColumns(mpsc::Sender<(Entity, usize)>);

impl Plugin for CountColumns {
    fn build(&self, app: &mut App) {
        let count = self.0.clone();
        app.add_systems(
            Last,
            move |dimension: Res<DimensionLabel>,
                  indices: Query<&ColumnIndex>,
                  mut ticks: Local<usize>| {
                *ticks += 1;
                if ticks.is_multiple_of(COLUMN_SAMPLE_TICKS) {
                    let columns = indices.iter().map(|index| index.len()).sum();
                    let _ = count.send((dimension.0, columns));
                }
            },
        );
    }
}

/// The packets and bytes the bridge handed to the connections, per tick and per connection.
fn report_traffic(measured: &[TickTimes]) {
    let (Some(first), Some(last)) = (measured.first(), measured.last()) else {
        return;
    };
    // The traffic of the first measured tick is in the snapshot that the others count from.
    let ticks = measured.len().saturating_sub(1).max(1) as f64;
    let total = &last.telemetry;
    let earlier = &first.telemetry;
    let a_tick = |count: u64| count as f64 / ticks;
    let since = |count: u64, earlier: u64| a_tick(count.saturating_sub(earlier));
    println!(
        "messages: {:.1} a tick, encode calls: {:.1} a tick, shared appends: {:.1} a tick ({:.1} KB a tick shared)",
        since(
            total.outbound_messages_consumed_total,
            earlier.outbound_messages_consumed_total
        ),
        since(total.encode_calls_total, earlier.encode_calls_total),
        since(total.shared_appends_total, earlier.shared_appends_total),
        since(total.shared_bytes_total, earlier.shared_bytes_total) / 1e3,
    );
    println!(
        "shared frames made: {:.1} a tick, appends of a made frame: {:.1} a tick",
        since(total.shared_frames_total, earlier.shared_frames_total),
        since(total.framed_appends_total, earlier.framed_appends_total),
    );
    let kinds: Vec<String> = total
        .packets
        .iter()
        .map(|(kind, count)| {
            let count = since(count, earlier.packets.get(kind));
            format!("{} {count:.1}", kind.name())
        })
        .collect();
    println!("packets a tick: {}", kinds.join(", "));
    let mut bytes: Vec<u64> = measured
        .iter()
        .flat_map(|times| times.session_bytes.iter().copied())
        .collect();
    bytes.sort_unstable();
    let Some(max) = bytes.last() else {
        println!("bytes a session a tick: no sessions");
        return;
    };
    let mean = bytes.iter().sum::<u64>() as f64 / bytes.len() as f64;
    let p95_index = ((bytes.len() - 1) as f64 * 0.95).round() as usize;
    println!(
        "bytes a session a tick: mean {mean:.0}, p95 {}, max {max}",
        bytes.get(p95_index).copied().unwrap_or(0),
    );
    let sessions = last.session_bytes.len().max(1) as f64;
    println!(
        "muxer bytes a session a tick: mean {:.0}",
        since(
            total.replication_bytes_total,
            earlier.replication_bytes_total
        ) / sessions,
    );
}

fn report(name: &str, durations: impl Iterator<Item = Duration>) {
    let mut sorted: Vec<Duration> = durations.collect();
    sorted.sort_unstable();
    let Some(max) = sorted.last() else {
        println!("{name}: no ticks");
        return;
    };
    let at = |quantile: f64| {
        let index = ((sorted.len() - 1) as f64 * quantile).round() as usize;
        sorted.get(index).copied().unwrap_or_default()
    };
    let mean = sorted.iter().sum::<Duration>() / sorted.len() as u32;
    println!(
        "{name}: mean {:.3} ms, p50 {:.3}, p95 {:.3}, p99 {:.3}, max {:.3}",
        mean.as_secs_f64() * 1e3,
        at(0.5).as_secs_f64() * 1e3,
        at(0.95).as_secs_f64() * 1e3,
        at(0.99).as_secs_f64() * 1e3,
        max.as_secs_f64() * 1e3,
    );
}

struct Counts {
    started: Instant,
    joined: AtomicUsize,
    columns: AtomicUsize,
    bots: Vec<BotCounts>,
}

impl Counts {
    fn new(bots: usize, started: Instant) -> Self {
        Self {
            started,
            joined: AtomicUsize::new(0),
            columns: AtomicUsize::new(0),
            bots: (0..bots).map(|_| BotCounts::default()).collect(),
        }
    }

    fn received(&self, index: usize, columns: usize) {
        self.columns.fetch_add(columns, Ordering::Relaxed);
        let Some(bot) = self.bots.get(index) else {
            return;
        };
        let millis = u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX);
        bot.columns.fetch_add(columns, Ordering::Relaxed);
        bot.first_millis.fetch_min(millis, Ordering::Relaxed);
        bot.last_millis.fetch_max(millis, Ordering::Relaxed);
    }

    fn join(&self) {
        self.joined.fetch_add(1, Ordering::Relaxed);
    }

    fn received_bytes(&self, index: usize, bytes: u64) {
        if let Some(bot) = self.bots.get(index) {
            bot.bytes.fetch_add(bytes, Ordering::Relaxed);
        }
    }

    /// The bytes each joined bot received since the last call.
    fn session_bytes(&self, received: &mut Vec<u64>) -> Vec<u64> {
        received.resize(self.bots.len(), 0);
        let mut deltas = Vec::new();
        for (bot, last) in self.bots.iter().zip(received) {
            let total = bot.bytes.load(Ordering::Relaxed);
            if total > 0 {
                deltas.push(total.saturating_sub(*last));
            }
            *last = total;
        }
        deltas
    }

    /// The columns per bot, by the dimension each bot ends up in, and how soon the bots got their
    /// first column.
    fn report(&self, dimensions: usize) {
        let mut names: Vec<&str> = (0..self.bots.len())
            .map(|index| destination(index, dimensions))
            .collect();
        names.sort_unstable();
        names.dedup();
        for dimension in names {
            let mut columns: Vec<usize> = (0..self.bots.len())
                .filter(|index| destination(*index, dimensions) == dimension)
                .filter_map(|index| self.bots.get(index))
                .map(|bot| bot.columns.load(Ordering::Relaxed))
                .collect();
            columns.sort_unstable();
            let median = columns.get(columns.len() / 2).copied().unwrap_or(0);
            println!(
                "{dimension}: {} bots, columns a bot min {}, p50 {median}, max {}",
                columns.len(),
                columns.first().copied().unwrap_or(0),
                columns.last().copied().unwrap_or(0),
            );
        }
        let starved = self
            .bots
            .iter()
            .filter(|bot| bot.columns.load(Ordering::Relaxed) == 0)
            .count();
        let mut firsts: Vec<u64> = self
            .bots
            .iter()
            .map(|bot| bot.first_millis.load(Ordering::Relaxed))
            .filter(|millis| *millis != u64::MAX)
            .collect();
        firsts.sort_unstable();
        let mut lasts: Vec<u64> = self
            .bots
            .iter()
            .filter(|bot| bot.columns.load(Ordering::Relaxed) > 0)
            .map(|bot| bot.last_millis.load(Ordering::Relaxed))
            .collect();
        lasts.sort_unstable();
        let median_seconds = |sorted: &[u64]| {
            let median = sorted.get(sorted.len() / 2).copied().unwrap_or(0);
            median as f64 / 1e3
        };
        println!(
            "bots with no column: {starved}, first column after p50 {:.1} s (max {:.1} s), last column at p50 {:.1} s",
            median_seconds(&firsts),
            firsts.last().copied().unwrap_or(0) as f64 / 1e3,
            median_seconds(&lasts),
        );
    }
}

/// The columns one bot received, and when the first and the last of them arrived.
struct BotCounts {
    /// The bytes of packet ids and bodies received since the join, without framing or compression.
    bytes: AtomicU64,
    columns: AtomicUsize,
    first_millis: AtomicU64,
    last_millis: AtomicU64,
}

impl Default for BotCounts {
    fn default() -> Self {
        Self {
            bytes: AtomicU64::new(0),
            columns: AtomicUsize::new(0),
            first_millis: AtomicU64::new(u64::MAX),
            last_millis: AtomicU64::new(0),
        }
    }
}

/// The name of the dimension the bot with `index` ends up in.
fn destination(index: usize, dimensions: usize) -> &'static str {
    DIMENSIONS
        .get(index % dimensions)
        .copied()
        .unwrap_or("minecraft:overworld")
}

async fn bot(
    address: std::net::SocketAddr,
    index: usize,
    spread: Spread,
    dimensions: usize,
    counts: &Counts,
) -> anyhow::Result<()> {
    let mut connection = common::join_bot(address, format!("bot{index}"), VIEW_DISTANCE).await?;
    counts.join();

    let heading = match spread {
        Spread::Apart => index as f64 * 2.399_963,
        Spread::Together => 0.7,
    };
    let step = DVec3::new(heading.cos(), 0.0, heading.sin()) * BLOCKS_PER_TICK;
    let mut destination = Some(destination(index, dimensions));
    let mut position: Option<DVec3> = None;
    let mut ticks = tokio::time::interval(TICK);
    loop {
        ticks.tick().await;
        while let Some(packet) = connection.try_recv()? {
            let id = VarInt(packet.id).written_size();
            let bytes = packet.payload.len().saturating_add(id);
            counts.received_bytes(index, bytes as u64);
            match common::answer(&mut connection, &packet)? {
                Answered::Teleported(to) => position = Some(to),
                Answered::Batch { columns } => counts.received(index, columns),
                Answered::Alive | Answered::Other => {}
            }
        }
        let mut moved_to = None;
        if let Some(at) = position.as_mut() {
            if let Some(dimension) = destination.take() {
                let command = format!("execute in {dimension} run tp @s 0 100 0");
                connection.write_packet(&ServerboundChatCommand {
                    command: Bounded(&command),
                });
                position = None;
            } else {
                *at += step;
                moved_to = Some(*at);
            }
        }
        common::end_tick(&mut connection, moved_to)?;
    }
}
