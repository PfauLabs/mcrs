use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use bevy_ecs::entity::Entity;
use bevy_ecs::query::QueryState;
use bevy_ecs::world::World;
use mcrs_metrics::Label;
use mcrs_minecraft_engine_bridge::OutboundQueue;
use mcrs_minecraft_engine_cells::DimensionStats;
use mcrs_minecraft_engine_connection::{BridgeTelemetry, PacketKind, ServerSideConnection};
use mcrs_minecraft_engine_edge::{EdgeStats, MuxerLink};
use mcrs_minecraft_engine_session::{Place, SessionPlacement};
use mcrs_minecraft_engine_tick::LoopStats;
use mcrs_minecraft_network::Traffic;
use mcrs_minecraft_protocol::ConnectionState;
use rustc_hash::FxHashMap;

use mcrs_minecraft_lobby_scenario::{Clock, micros};
use mcrs_minecraft_lobby_scenario::{EdgeLoad, TickRecord};

const EDGE_STATS_TICKS: usize = 20;
const EXPECTED_TICKS: usize = 64 * 1024;

pub(crate) type Latest = Arc<Mutex<EdgeLoad>>;

type Connections = QueryState<(
    Entity,
    &'static ServerSideConnection,
    &'static ConnectionState,
    Option<&'static OutboundQueue>,
)>;

pub(crate) struct Recorder {
    clock: Clock,
    records: Vec<TickRecord>,
    current: TickRecord,
    connections: Connections,
    placements: QueryState<&'static SessionPlacement>,
    live: FxHashMap<Entity, Traffic>,
    traffic: Traffic,
    seen: Totals,
    latest: Latest,
    orders: Receiver<Sender<Vec<TickRecord>>>,
}

#[derive(Clone, Copy, Default)]
struct Totals {
    passes_seconds: f64,
    passes: u64,
    dimension_seconds: f64,
    skipped_ticks: u64,
    allocations: u64,
}

impl Totals {
    fn read(world: &World) -> Self {
        let loops = world.get_resource::<LoopStats>();
        let dimensions = world.get_resource::<DimensionStats>();
        Self {
            passes_seconds: loops.map_or(0.0, |stats| stats.between_ticks.sum()),
            passes: loops.map_or(0, |stats| stats.between_ticks.count()),
            skipped_ticks: loops.map_or(0, |stats| stats.skipped_ticks),
            dimension_seconds: dimensions.map_or(0.0, |stats| {
                stats.iter().map(|(_, stat)| stat.ticks.sum()).sum()
            }),
            allocations: mcrs_test_alloc::allocations() as u64,
        }
    }
}

fn seconds_to_us(seconds: f64) -> u64 {
    (seconds * 1e6).max(0.0) as u64
}

impl Recorder {
    pub fn new(
        world: &mut World,
        clock: Clock,
        latest: Latest,
        orders: Receiver<Sender<Vec<TickRecord>>>,
    ) -> Self {
        let now = clock.now();
        Self {
            clock,
            records: Vec::with_capacity(EXPECTED_TICKS),
            current: TickRecord {
                start_us: now,
                planned_us: now,
                ..TickRecord::default()
            },
            connections: world.query(),
            placements: world.query(),
            live: FxHashMap::default(),
            traffic: Traffic::default(),
            seen: Totals::default(),
            latest,
            orders,
        }
    }

    pub(crate) fn delivered(&mut self, world: &mut World, updated: Instant, deadline: Instant) {
        let started = self.clock.now();
        let updated_us = self.clock.at(updated);
        self.current.update_us = updated_us.saturating_sub(self.current.start_us);
        self.current.delivery_us = started.saturating_sub(updated_us);
        self.current.next_deadline_us = self.clock.at(deadline);
        self.current.edge = self.read_edge(world);
        *self.latest.lock().unwrap_or_else(PoisonError::into_inner) = self.current.edge;
        self.current.probe_us = self.clock.now().saturating_sub(started);
    }

    pub(crate) fn drained(&mut self, world: &World) {
        let now = Totals::read(world);
        let before = std::mem::replace(&mut self.seen, now);
        self.current.passes_us = seconds_to_us(now.passes_seconds - before.passes_seconds);
        self.current.passes = now.passes.saturating_sub(before.passes);
        self.current.dimensions_us =
            seconds_to_us(now.dimension_seconds - before.dimension_seconds);
        self.current.skipped_ticks = now.skipped_ticks.saturating_sub(before.skipped_ticks);
        self.current.loop_allocations = now.allocations.wrapping_sub(before.allocations);
        while let Ok(reply) = self.orders.try_recv() {
            let taken = std::mem::take(&mut self.records);
            if reply.send(taken).is_err() {
                tracing::warn!("the control connection ended before it took the ticks");
            }
        }
        let end_us = self.clock.now();
        self.current.end_us = end_us;
        if let Some(muxer) = world.get_resource::<MuxerLink>() {
            self.current.edge.muxer_lag_ticks = muxer.lag_ticks();
        }
        self.records.push(self.current);
        self.current = TickRecord {
            start_us: end_us,
            planned_us: self.current.next_deadline_us,
            ..TickRecord::default()
        };
    }

    fn read_edge(&mut self, world: &mut World) -> EdgeLoad {
        let mut edge = EdgeLoad::default();
        let mut open = 0usize;
        for (entity, connection, state, queue) in self.connections.iter(world) {
            open += 1;
            match state {
                ConnectionState::Game => edge.game += 1,
                ConnectionState::Configuration => edge.configuration += 1,
                _ => edge.login += 1,
            }
            let unsent = connection.raw.unsent_bytes() as u64;
            edge.unsent_bytes += unsent;
            edge.unsent_bytes_max = edge.unsent_bytes_max.max(unsent);
            edge.connections_behind += u32::from(unsent > 0);
            edge.queued_packets += queue.map_or(0, |queue| queue.total_len() as u64);
            let now = connection.raw.traffic().read();
            let before = self.live.insert(entity, now).unwrap_or_default();
            self.traffic.sent_bytes += now.sent_bytes.saturating_sub(before.sent_bytes);
            self.traffic.sent_frames += now.sent_frames.saturating_sub(before.sent_frames);
            self.traffic.framing += now.framing.saturating_sub(before.framing);
        }
        if self.live.len() > open {
            self.live
                .retain(|&entity, _| world.get::<ServerSideConnection>(entity).is_some());
        }
        for placement in self.placements.iter(world) {
            edge.in_dimension += u32::from(matches!(placement.place(), Place::InDim(_)));
        }
        edge.sent_bytes_total = self.traffic.sent_bytes;
        edge.sent_frames_total = self.traffic.sent_frames;
        edge.framing_us_total = micros(self.traffic.framing);
        if let Some(telemetry) = world.get_resource::<BridgeTelemetry>() {
            edge.packets_total = PacketKind::ALL.map(|kind| telemetry.packets.get(kind));
            edge.encoded_total = telemetry.encode_calls_total;
            edge.shared_total = telemetry.shared_appends_total;
        }
        if let Some(stats) = world.get_resource::<EdgeStats>() {
            edge.awaited_columns = stats.awaited_columns as u64;
            edge.queued_columns = stats.queued_columns as u64;
        }
        if self.records.len().is_multiple_of(EDGE_STATS_TICKS)
            && let Some(mut muxer) = world.get_resource_mut::<MuxerLink>()
        {
            muxer.measure();
        }
        edge
    }
}
