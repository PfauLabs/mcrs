use std::fs::File;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::Context;
use mcrs_process_usage::{CpuReport, cpu_between, snapshot};
use tokio::runtime::Runtime;

use crate::compare::medians;
use crate::environment;
use crate::launch::Launch;
use crate::metrics::{Metrics, Sheet, warnings};
use crate::report::{Load, PhasePackets, Report, Series, table};
use mcrs_minecraft_lobby_crowd::Bot;
use mcrs_minecraft_lobby_crowd::{Crowd, Order};
use mcrs_minecraft_lobby_crowd::{Dice, Stream, burst, evenly_random, time};
use mcrs_minecraft_lobby_scenario::Clock;
use mcrs_minecraft_lobby_scenario::Scenario;
use mcrs_minecraft_lobby_scenario::{ClientSample, JoinKind, PacketCount, Phase, PhaseWindow};
use mcrs_minecraft_lobby_scenario::{Hello, ServerControl, ServerSetup};
use mcrs_process_usage::unix_now;

const LONGEST_RELEASE: Duration = Duration::from_secs(5);
const SAMPLE_EVERY: Duration = Duration::from_millis(100);
const QUIET: Duration = Duration::from_secs(2);
const QUIET_CORES: f64 = 0.15;
const WARMUP_LIMIT: Duration = Duration::from_secs(60);
const BASELINE_JOINS_PER_SECOND: f64 = 30.0;
const START_DELAY: Duration = Duration::from_millis(200);

pub(crate) struct Remote {
    pub(crate) game: SocketAddr,
    pub(crate) control: SocketAddr,
}

pub(crate) struct RunPlan {
    pub(crate) scenario: Scenario,
    pub(crate) launch: Launch,
    pub(crate) remote: Option<Remote>,
    pub(crate) repeat: usize,
    pub(crate) out: Option<PathBuf>,
}

pub(crate) fn run_all(plan: &RunPlan) -> anyhow::Result<()> {
    let lock = File::create(std::env::temp_dir().join("mcrs-lobby-bench.lock"))?;
    lock.try_lock()
        .context("another lobby-bench runs on this machine")?;
    let out = plan.out.clone().unwrap_or_else(|| {
        let name = format!("{}-{}", unix_now(), plan.scenario.name);
        PathBuf::from("target/lobby-bench").join(name)
    });
    let mut reports: Vec<Report> = Vec::new();
    for turn in 1..=plan.repeat {
        let folder = out.join(format!("run-{turn}"));
        std::fs::create_dir_all(&folder)?;
        let report = run_once(plan, &folder)?;
        println!("\nrun {turn} of {}: {}", plan.repeat, folder.display());
        println!("{}", table(&report.metrics, &report.phases)?);
        for reason in &report.invalid {
            println!("INVALID: {reason}");
        }
        for warning in &report.warnings {
            println!("WARNING: {warning}");
        }
        for (reason, count) in &report.lost_bots {
            println!("lost bots: {count} x {reason}");
        }
        for (reason, count) in &report.failed_attempts {
            println!("failed attempts: {count} x {reason}");
        }
        reports.push(report);
    }
    if let Some(first) = reports.first().filter(|_| reports.len() > 1) {
        let valid: Vec<Report> = reports
            .iter()
            .filter(|report| report.invalid.is_empty())
            .cloned()
            .collect();
        println!("\nmedians of {} valid runs", valid.len());
        println!("{}", table(&medians(&valid), &first.phases)?);
    }
    println!("{}", out.display());
    Ok(())
}

fn run_once(plan: &RunPlan, out: &Path) -> anyhow::Result<Report> {
    let environment = environment::read();
    let started_unix = unix_now();
    let clock = Clock::start();
    let launched = match &plan.remote {
        Some(_) => None,
        None => Some(plan.launch.start(&plan.scenario.server, out)?),
    };
    let address = match (&plan.remote, &launched) {
        (Some(remote), _) => remote.control,
        (None, Some(launched)) => launched.control,
        (None, None) => anyhow::bail!("no server to load"),
    };
    let mut control = ServerControl::connect(address, clock)?;
    let hello = control.hello()?;
    if plan.remote.is_some() {
        check_setup(&plan.scenario.server, hello.setup.as_ref())?;
    }
    let game = plan
        .remote
        .as_ref()
        .map_or(hello.game, |remote| remote.game);
    let crowd = Arc::new(Crowd::new(game, clock, plan.scenario.clone()));
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .thread_name("bench-bots")
        .build()?;
    let mut driver = Driver {
        control,
        crowd: Arc::clone(&crowd),
        runtime,
        samples: Vec::new(),
        phases: Vec::new(),
        packets: Vec::new(),
        counted: Vec::new(),
        planned_joins: 0,
    };
    let cpu = driver.play_all(&hello)?;
    let server = driver.control.collect()?;
    let clock_error_us = driver.control.clock_error_us;
    driver.release_everyone();
    if let Some(launched) = launched {
        driver.control.quit()?;
        launched.wait()?;
    }
    driver.runtime.shutdown_timeout(Duration::from_secs(5));
    let (joins, losses, probes) = crowd.take_records();
    let series = Series {
        phases: driver.phases,
        server,
        clients: driver.samples,
        joins,
        losses,
        probes,
        packets: driver.packets,
        packet_kinds: hello.packet_kinds.clone(),
        counts_allocations: hello.counts_allocations,
    };
    series.save(out)?;
    let metrics = Sheet::of(&series).values;
    let load = Load {
        busy_cores: cpu.busy_cores,
        other_cores: cpu.other_cores,
        others: cpu.top_other_processes.iter().map(Into::into).collect(),
    };
    let report = Report {
        scenario: plan.scenario.clone(),
        environment,
        started_unix,
        clock_error_us,
        invalid: faults(&metrics, &load, &series, &hello),
        warnings: warnings(&series),
        load,
        phases: series.phases.clone(),
        lost_bots: series.lost(),
        failed_attempts: series.failed_attempts(),
        metrics,
    };
    std::fs::write(
        out.join("report.json"),
        serde_json::to_string_pretty(&report)?,
    )?;
    Ok(report)
}

fn check_setup(scenario: &ServerSetup, server: Option<&ServerSetup>) -> anyhow::Result<()> {
    let Some(server) = server else {
        eprintln!("the server does not report its settings, so they are not checked");
        return Ok(());
    };
    anyhow::ensure!(
        server == scenario,
        "the settings of the server differ from the scenario; start the server with `--setup` \
         and the output of `lobby-bench setup`\nserver:   {}\nscenario: {}",
        serde_json::to_string(server)?,
        serde_json::to_string(scenario)?
    );
    Ok(())
}

fn faults(metrics: &Metrics, load: &Load, series: &Series, hello: &Hello) -> Vec<String> {
    let mut faults = Vec::new();
    let mut limit = |name: &str, most: f64, what: &str| {
        if let Some(value) = metrics.get(name).filter(|value| **value > most) {
            faults.push(format!("{what}: {name} is {value}, the limit is {most}"));
        }
    };
    limit(
        "join.start_lag_ms.p99",
        25.0,
        "the bots did not keep the join schedule",
    );
    for phase in ["burst", "drain", "steady"] {
        limit(
            &format!("{phase}.late_bot_ticks_percent"),
            1.0,
            "the generator was too slow",
        );
        limit(
            &format!("{phase}.probe.p99"),
            2.0,
            "the recorder took too long in a tick",
        );
    }
    let planned = metrics.get("join.planned").copied().unwrap_or(0.0);
    let loaded = metrics.get("join.loaded").copied().unwrap_or(0.0);
    if loaded < planned {
        faults.push(format!("{} joins did not finish", planned - loaded));
    }
    if !series.losses.is_empty() {
        faults.push(format!("{} bots were lost", series.losses.len()));
    }
    if load.other_cores > 4.0 {
        let names: Vec<_> = load
            .others
            .iter()
            .map(|other| format!("{} {}", other.name, other.cores))
            .collect();
        faults.push(format!(
            "other processes used {} cores: {}",
            load.other_cores,
            names.join(", ")
        ));
    }
    if hello.debug_build {
        faults.push("the server is a debug build".to_owned());
    }
    faults
}

struct Driver {
    control: ServerControl,
    crowd: Arc<Crowd>,
    runtime: Runtime,
    samples: Vec<ClientSample>,
    phases: Vec<PhaseWindow>,
    packets: Vec<PhasePackets>,
    counted: Vec<PacketCount>,
    planned_joins: u64,
}

impl Driver {
    fn play_all(&mut self, hello: &Hello) -> anyhow::Result<CpuReport> {
        let scenario = self.crowd.scenario.clone();
        let seconds = scenario.seconds;
        let begun = self.begin();
        self.wait_quiet()?;
        let spread = time(scenario.baseline_players as f64 / BASELINE_JOINS_PER_SECOND);
        let from = Instant::now() + START_DELAY;
        for bot in 0..scenario.baseline_players {
            let at = spread.mul_f64(bot as f64 / scenario.baseline_players as f64);
            self.join(bot, from + at, JoinKind::Baseline);
        }
        self.pause_until(from + spread);
        self.wait_loaded(seconds.drain_limit)?;
        self.end(Phase::Warmup, begun);

        let begun = self.begin();
        self.pause(seconds.baseline);
        self.end(Phase::Baseline, begun);

        let before = snapshot();
        let schedule = burst(&scenario);
        let from = Instant::now() + START_DELAY;
        for (joiner, at) in schedule.joins.iter().enumerate() {
            let bot = scenario.baseline_players + joiner;
            self.join(bot, from + *at, JoinKind::Burst);
        }
        self.pause_until(from);
        let begun = self.begin();
        let mut leavers = Dice::new(scenario.seed, Stream::Leavers, 0);
        for at in &schedule.leaves {
            self.pause_until(from + *at);
            self.order_one(&mut leavers, Order::Leave);
        }
        self.pause_until(from + schedule.length);
        self.end(Phase::Burst, begun);

        let begun = self.begin();
        self.wait_loaded(seconds.drain_limit)?;
        self.end(Phase::Drain, begun);

        let begun = self.begin();
        self.churn(&scenario, &mut leavers);
        self.end(Phase::Steady, begun);
        let after = snapshot();

        let begun = self.begin();
        self.disconnect(&scenario);
        self.end(Phase::Disconnect, begun);

        let begun = self.begin();
        self.pause(seconds.recovery);
        self.end(Phase::Recovery, begun);
        let server = i32::try_from(hello.pid)?;
        Ok(cpu_between(&before, &after, server, &[]))
    }

    fn join(&mut self, bot: usize, at: Instant, kind: JoinKind) {
        self.planned_joins += 1;
        let bot = Bot {
            crowd: Arc::clone(&self.crowd),
            number: bot,
            turn: 0,
        };
        self.runtime.spawn(bot.live(at, kind));
    }

    fn begin(&mut self) -> u64 {
        self.samples.push(self.crowd.sample());
        self.counted = self.crowd.packet_counts();
        self.crowd.clock.now()
    }

    fn end(&mut self, phase: Phase, from_us: u64) {
        self.samples.push(self.crowd.sample());
        let mut packets = self.crowd.packet_counts();
        for (packet, before) in packets.iter_mut().zip(&self.counted) {
            packet.count -= before.count;
            packet.bytes -= before.bytes;
        }
        self.packets.push(PhasePackets { phase, packets });
        let to_us = self.crowd.clock.now();
        eprintln!(
            "{:<11}{:>7.1} s, {} online",
            phase.name(),
            to_us.saturating_sub(from_us) as f64 / 1e6,
            self.crowd.online_bots().len()
        );
        self.phases.push(PhaseWindow {
            phase,
            from_us,
            to_us,
        });
    }

    fn pause(&mut self, seconds: f64) {
        self.pause_until(Instant::now() + time(seconds));
    }

    fn pause_until(&mut self, until: Instant) {
        loop {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return;
            }
            std::thread::sleep(left.min(SAMPLE_EVERY));
            self.samples.push(self.crowd.sample());
        }
    }

    fn wait_quiet(&mut self) -> anyhow::Result<()> {
        let limit = Instant::now() + WARMUP_LIMIT;
        while Instant::now() < limit {
            let (before, _) = self.control.load()?;
            self.pause_until(Instant::now() + QUIET);
            let (after, _) = self.control.load()?;
            if after.saturating_sub(before) as f64 / 1e6 < QUIET_CORES * QUIET.as_secs_f64() {
                return Ok(());
            }
        }
        eprintln!("the server never became quiet; the run starts anyway");
        Ok(())
    }

    fn wait_loaded(&mut self, limit_seconds: f64) -> anyhow::Result<()> {
        let limit = Instant::now() + time(limit_seconds);
        while Instant::now() < limit {
            let (_, edge) = self.control.load()?;
            let is_empty = edge.queued_packets == 0 && edge.unsent_bytes == 0;
            if is_empty && self.crowd.finished_joins() >= self.planned_joins {
                return Ok(());
            }
            self.pause_until(Instant::now() + SAMPLE_EVERY);
        }
        Ok(())
    }

    fn release_everyone(&mut self) {
        for bot in self.crowd.online_bots() {
            self.crowd.order(bot, Order::Leave);
        }
        let limit = Instant::now() + LONGEST_RELEASE;
        while Instant::now() < limit && !self.crowd.online_bots().is_empty() {
            self.pause_until(Instant::now() + SAMPLE_EVERY);
        }
    }

    fn order_one(&self, dice: &mut Dice, order: Order) {
        let observers = self.crowd.scenario.crowd.observers;
        let online = self.crowd.online_bots();
        let others: Vec<usize> = online.into_iter().filter(|bot| *bot >= observers).collect();
        if let Some(&bot) = others.get(dice.below(others.len())) {
            self.crowd.order(bot, order);
        }
    }

    fn churn(&mut self, scenario: &Scenario, leavers: &mut Dice) {
        let from = Instant::now();
        let steady = scenario.seconds.steady;
        let share = scenario.churn_percent_per_minute / 100.0 * steady / 60.0;
        let count = (self.crowd.online_bots().len() as f64 * share).round() as usize;
        let mut dice = Dice::new(scenario.seed, Stream::Churn, 0);
        for at in evenly_random(count, steady, &mut dice) {
            self.pause_until(from + at);
            self.order_one(leavers, Order::Rejoin);
        }
        self.pause_until(from + time(steady));
    }

    fn disconnect(&mut self, scenario: &Scenario) {
        let from = Instant::now();
        let seconds = scenario.seconds.disconnect;
        let mut online = self.crowd.online_bots();
        online.reverse();
        online.truncate(online.len().saturating_sub(scenario.final_players));
        let mut dice = Dice::new(scenario.seed, Stream::Disconnect, 0);
        let times = evenly_random(online.len(), seconds, &mut dice);
        for (bot, at) in online.into_iter().zip(times) {
            self.pause_until(from + at);
            self.crowd.order(bot, Order::Leave);
        }
        self.pause_until(from + time(seconds) + Duration::from_secs(1));
    }
}
