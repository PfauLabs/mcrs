use std::collections::BTreeMap;

use crate::report::Series;
use mcrs_minecraft_lobby_scenario::{
    EdgeLoad, JoinKind, JoinRecord, Phase, PhaseWindow, TickRecord,
};

const TICK_US: f64 = 50_000.0;
const WINDOW_US: u64 = 1_000_000;

pub(crate) type Metrics = BTreeMap<String, f64>;

const LEAST_LAG_GROWTH: f64 = 1.0;

pub(crate) fn warnings(series: &Series) -> Vec<String> {
    let mut phases = series.phases.iter();
    let Some(window) = phases.rfind(|window| window.phase == Phase::Steady) else {
        return Vec::new();
    };
    let lag: Vec<f64> = series
        .server
        .ticks
        .iter()
        .filter(|tick| window.holds(tick.start_us))
        .map(|tick| f64::from(tick.edge.muxer_lag_ticks))
        .collect();
    let quarter = lag.len() / 4;
    if quarter == 0 {
        return Vec::new();
    }
    let mean_of_quarter_from_end = |skipped: usize| {
        let ticks = lag.iter().rev().skip(skipped).take(quarter);
        ticks.sum::<f64>() / quarter as f64
    };
    let last = mean_of_quarter_from_end(0);
    let before = mean_of_quarter_from_end(quarter);
    if last - before <= LEAST_LAG_GROWTH {
        return Vec::new();
    }
    vec![format!(
        "the Muxer lag still grew at the end of the steady phase: \
         {before:.1} to {last:.1} ticks"
    )]
}

#[derive(Default)]
pub(crate) struct Sheet {
    pub(crate) values: Metrics,
}

fn percentile(sorted: &[f64], share: f64) -> Option<f64> {
    let rank = (sorted.len() as f64 * share).ceil() as usize;
    sorted.get(rank.saturating_sub(1)).copied()
}

impl Sheet {
    fn put(&mut self, phase: &str, name: &str, value: f64) {
        self.values
            .insert(format!("{phase}.{name}"), (value * 1000.0).round() / 1000.0);
    }

    fn spread(&mut self, phase: &str, name: &str, mut values: Vec<f64>) {
        if values.is_empty() {
            return;
        }
        values.sort_unstable_by(f64::total_cmp);
        let count = values.len();
        let mean = values.iter().sum::<f64>() / count as f64;
        self.put(phase, &format!("{name}.mean"), mean);
        let shares = [
            ("p50", 0.5, 1),
            ("p90", 0.9, 10),
            ("p95", 0.95, 20),
            ("p99", 0.99, 100),
            ("p99.9", 0.999, 1000),
        ];
        for (label, share, least) in shares {
            if count >= least
                && let Some(value) = percentile(&values, share)
            {
                self.put(phase, &format!("{name}.{label}"), value);
            }
        }
        if let Some(&most) = values.last() {
            self.put(phase, &format!("{name}.max"), most);
        }
    }

    fn over(&mut self, phase: &str, name: &str, values: &[f64]) {
        for limit in [25, 50, 100, 150, 200, 250] {
            let count = values.iter().filter(|&&ms| ms > f64::from(limit)).count();
            self.put(phase, &format!("{name}.over_{limit}"), count as f64);
        }
    }

    pub(crate) fn of(series: &Series) -> Self {
        let mut sheet = Self::default();
        for window in &series.phases {
            sheet.ticks(window, series);
            sheet.edge(window, series);
            sheet.resources(window, series);
            sheet.clients(window, series);
            sheet.packets(window, series);
        }
        sheet.joins(series);
        sheet
    }

    fn ticks(&mut self, window: &PhaseWindow, series: &Series) {
        let phase = window.phase.name();
        let ticks = &series.server.ticks;
        let held: Vec<(&TickRecord, Option<&TickRecord>)> = ticks
            .iter()
            .zip(ticks.iter().skip(1).map(Some).chain([None]))
            .filter(|(tick, _)| window.holds(tick.start_us))
            .collect();
        if held.is_empty() {
            return;
        }
        let ms = |us: u64| us as f64 / 1e3;
        let of = |read: fn(&TickRecord) -> u64| -> Vec<f64> {
            held.iter().map(|(tick, _)| ms(read(tick))).collect()
        };
        let mspt = of(|tick| tick.update_us + tick.delivery_us);
        let work = of(TickRecord::work_us);
        let intervals: Vec<f64> = held
            .iter()
            .filter_map(|(tick, next)| Some(ms((*next)?.start_us - tick.start_us)))
            .collect();
        self.put(phase, "ticks", held.len() as f64);
        self.over(phase, "mspt", &mspt);
        self.over(phase, "work", &work);
        self.over(phase, "interval", &intervals);
        let hidden = held.iter().filter(|(tick, next)| {
            next.is_some_and(|next| next.start_us - tick.start_us > 100_000)
                && tick.update_us + tick.delivery_us < 100_000
        });
        self.put(phase, "hidden_stalls", hidden.count() as f64);
        self.spread(phase, "mspt", mspt);
        self.spread(phase, "work", work);
        self.spread(phase, "interval", intervals);
        self.spread(phase, "update", of(|tick| tick.update_us));
        self.spread(phase, "between_ticks", of(|tick| tick.delivery_us));
        self.spread(phase, "flush", of(|tick| tick.passes_us));
        self.spread(phase, "dimensions", of(|tick| tick.dimensions_us));
        self.spread(phase, "probe", of(|tick| tick.probe_us));
        let late = of(|tick| tick.start_us.saturating_sub(tick.planned_us));
        let catch_up = late.iter().filter(|&&late| late * 1e3 > TICK_US).count();
        self.put(phase, "catch_up_ticks", catch_up as f64);
        self.spread(phase, "late", late);
        let skipped: u64 = held.iter().map(|(tick, _)| tick.skipped_ticks).sum();
        self.put(phase, "skipped_ticks", skipped as f64);
        self.put(phase, "tps", held.len() as f64 / window.seconds().max(1e-3));
        let mut windows: BTreeMap<u64, u32> = BTreeMap::new();
        for (tick, _) in &held {
            *windows
                .entry((tick.start_us - window.from_us) / WINDOW_US)
                .or_default() += 1;
        }
        let whole = (window.to_us - window.from_us) / WINDOW_US;
        let counts = (0..whole).map(|at| windows.get(&at).copied().unwrap_or(0));
        if let Some(least) = counts.min() {
            self.put(phase, "tps_1s.min", f64::from(least));
        }
        if series.counts_allocations {
            let allocations = held.iter().map(|(tick, _)| tick.loop_allocations as f64);
            self.spread(phase, "loop_allocations", allocations.collect());
        }
    }

    fn edge(&mut self, window: &PhaseWindow, series: &Series) {
        let phase = window.phase.name();
        let held = series.server.ticks.iter();
        let held: Vec<_> = held
            .filter(|tick| window.holds(tick.start_us))
            .map(|tick| tick.edge)
            .collect();
        let (Some(first), Some(last)) = (held.first(), held.last()) else {
            return;
        };
        let most = |read: fn(&EdgeLoad) -> u64| held.iter().map(read).max().unwrap_or(0) as f64;
        self.put(
            phase,
            "queued_packets.max",
            most(|edge| edge.queued_packets),
        );
        self.put(phase, "unsent_kb.max", most(|edge| edge.unsent_bytes) / 1e3);
        self.put(
            phase,
            "unsent_kb.max_one",
            most(|edge| edge.unsent_bytes_max) / 1e3,
        );
        self.put(
            phase,
            "awaited_columns.max",
            most(|edge| edge.awaited_columns),
        );
        self.put(
            phase,
            "connections_behind.max",
            most(|edge| u64::from(edge.connections_behind)),
        );
        self.put(phase, "in_game.max", most(|edge| u64::from(edge.game)));
        let lag = held.iter().map(|edge| f64::from(edge.muxer_lag_ticks));
        self.spread(phase, "muxer_lag_ticks", lag.collect());
        let framing = last.framing_us_total.saturating_sub(first.framing_us_total);
        self.put(phase, "framing_cpu_ms", framing as f64 / 1e3);
        for (kind, name) in series.packet_kinds.iter().enumerate() {
            let read = |edge: &EdgeLoad| edge.packets_total.get(kind).copied().unwrap_or(0);
            let sent = read(last).saturating_sub(read(first));
            self.put(phase, &format!("server_packets.{name}"), sent as f64);
        }
    }

    fn resources(&mut self, window: &PhaseWindow, series: &Series) {
        let phase = window.phase.name();
        let rows = series.server.resources.iter();
        let held: Vec<_> = rows.filter(|row| window.holds(row.at_us)).collect();
        let (Some(first), Some(last)) = (held.first(), held.last()) else {
            return;
        };
        let seconds = last.at_us.saturating_sub(first.at_us).max(1) as f64 / 1e6;
        let cpu_ms = last.cpu_us.saturating_sub(first.cpu_us) as f64 / 1e3;
        self.put(phase, "server_cores", cpu_ms / 1e3 / seconds);
        self.put(phase, "server_cpu_ms", cpu_ms);
        let peak = held.iter().map(|row| row.rss_bytes).max().unwrap_or(0);
        self.put(phase, "server_rss_mb.max", peak as f64 / 1e6);
        self.put(phase, "server_rss_mb.end", last.rss_bytes as f64 / 1e6);
        self.put(
            phase,
            "server_private_mb.end",
            last.private_bytes as f64 / 1e6,
        );
        if series.counts_allocations {
            let count = last.allocations.saturating_sub(first.allocations);
            let bytes = last.allocated_bytes.saturating_sub(first.allocated_bytes);
            self.put(phase, "allocations_per_s", count as f64 / seconds);
            self.put(phase, "allocated_mb_per_s", bytes as f64 / 1e6 / seconds);
        }
        let threads = series.server.threads.iter();
        if let Some(row) = threads.rev().find(|row| window.holds(row.at_us)) {
            self.put(phase, "server_threads", f64::from(row.threads));
            self.put(phase, "server_open_files", f64::from(row.open_files));
        }
    }

    fn clients(&mut self, window: &PhaseWindow, series: &Series) {
        let phase = window.phase.name();
        let rows = series.clients.iter();
        let held: Vec<_> = rows.filter(|row| window.holds(row.at_us)).collect();
        let (Some(first), Some(last)) = (held.first(), held.last()) else {
            return;
        };
        let seconds = last.at_us.saturating_sub(first.at_us).max(1) as f64 / 1e6;
        let received = last.received_bytes.saturating_sub(first.received_bytes);
        self.put(phase, "egress_mbit", received as f64 * 8.0 / 1e6 / seconds);
        self.put(phase, "egress_mb", received as f64 / 1e6);
        let peak = held.iter().zip(held.iter().skip(10)).map(|(from, to)| {
            let bytes = to.received_bytes.saturating_sub(from.received_bytes);
            bytes as f64 * 8.0 / to.at_us.saturating_sub(from.at_us).max(1) as f64
        });
        self.put(phase, "egress_mbit_1s.max", peak.fold(0.0, f64::max));
        self.put(phase, "online.end", last.online as f64);
        let online = last.online.max(1) as f64;
        self.put(
            phase,
            "shown_players.mean",
            last.shown_players as f64 / online,
        );
        self.put(phase, "shown_players.max", last.shown_players_max as f64);
        let ticks = last.bot_ticks.saturating_sub(first.bot_ticks).max(1) as f64;
        let late = last.late_bot_ticks.saturating_sub(first.late_bot_ticks);
        self.put(phase, "late_bot_ticks_percent", late as f64 * 100.0 / ticks);
        let cpu = last.cpu_us.saturating_sub(first.cpu_us) as f64 / 1e6;
        self.put(phase, "generator_cores", cpu / seconds);
        let answers = series.probes.iter();
        let answers = answers
            .filter(|probe| window.holds(probe.scheduled_us) && probe.answered_us > 0)
            .map(|probe| probe.answered_us.saturating_sub(probe.scheduled_us) as f64 / 1e3);
        self.spread(phase, "answer_ms", answers.collect());
    }

    fn packets(&mut self, window: &PhaseWindow, series: &Series) {
        let phase = window.phase.name();
        let rows = series
            .packets
            .iter()
            .filter(|row| row.phase == window.phase);
        for packet in rows.flat_map(|row| &row.packets) {
            if packet.count > 0 {
                let name = &packet.name;
                self.put(phase, &format!("packets.{name}"), packet.count as f64);
                self.put(
                    phase,
                    &format!("packet_kb.{name}"),
                    packet.bytes as f64 / 1e3,
                );
            }
        }
    }

    fn joins(&mut self, series: &Series) {
        for (kind, phase) in [(JoinKind::Burst, "join"), (JoinKind::Rejoin, "rejoin")] {
            let joins: Vec<_> = series.joins.iter().filter(|row| row.kind == kind).collect();
            if joins.is_empty() {
                continue;
            }
            self.put(phase, "planned", joins.len() as f64);
            let loaded = joins.iter().filter(|row| row.loaded_us.is_some());
            self.put(phase, "loaded", loaded.count() as f64);
            let tries: usize = joins.iter().map(|row| row.failures.len()).sum();
            self.put(phase, "failed_attempts", tries as f64);
            let stage = |read: fn(&JoinRecord) -> Option<u64>| {
                let ends = joins.iter().filter_map(|row| {
                    Some(read(row)?.saturating_sub(row.scheduled_us) as f64 / 1e3)
                });
                ends.collect::<Vec<f64>>()
            };
            self.spread(phase, "start_lag_ms", stage(|row| Some(row.started_us)));
            self.spread(phase, "connected_ms", stage(|row| row.connected_us));
            self.spread(phase, "login_ms", stage(|row| row.login_us));
            self.spread(phase, "configured_ms", stage(|row| row.configured_us));
            self.spread(phase, "play_ms", stage(|row| row.play_us));
            self.spread(phase, "position_ms", stage(|row| row.position_us));
            self.spread(phase, "spawn_ms", stage(|row| row.spawn_us));
            self.spread(phase, "loaded_ms", stage(|row| row.loaded_us));
        }
    }
}
