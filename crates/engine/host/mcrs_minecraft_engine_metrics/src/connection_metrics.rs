use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use bevy_app::{App, Last, Plugin};
use bevy_ecs::component::Component;
use bevy_ecs::lifecycle::{Add, Remove};
use bevy_ecs::observer::On;
use bevy_ecs::resource::Resource;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::system::{Commands, Local, Query, Res, ResMut};
use mcrs_metrics::{Histogram, Page};
use mcrs_minecraft_engine_bridge::{Latency, OutboundQueue};
use mcrs_minecraft_engine_connection::server_side_connection_event::Join;
use mcrs_minecraft_engine_connection::{Accepting, BridgeTelemetry, ServerSideConnection};
use mcrs_minecraft_engine_session::{Place, SessionPlacement};
use mcrs_minecraft_network::{Traffic, TrafficMeter};
use mcrs_minecraft_protocol::ConnectionState;

use crate::exporter::{CollectMetrics, add_page};

pub struct ConnectionMetricsPlugin;

impl Plugin for ConnectionMetricsPlugin {
    fn build(&self, app: &mut App) {
        add_page(app);
        app.init_resource::<ClosedConnections>();
        app.init_resource::<JoinTimes>();
        app.add_observer(start_join_clock);
        app.add_observer(record_join);
        app.add_observer(keep_totals);
        app.add_systems(
            Last,
            settle_closed.run_if(has_closing).before(CollectMetrics),
        );
        app.add_systems(
            Last,
            (write_connections, write_sessions, write_latency, write_ends).in_set(CollectMetrics),
        );
    }
}

#[derive(Component)]
struct ConnectedAt(Instant);

#[derive(Resource, Default)]
struct JoinTimes(BTreeMap<&'static str, Histogram<9>>);

const JOIN_SECONDS: Histogram<9> =
    Histogram::new([0.05, 0.1, 0.25, 0.5, 1.0, 2.5, 5.0, 10.0, 30.0]);

fn start_join_clock(add: On<Add<ServerSideConnection>>, mut commands: Commands) {
    commands
        .entity(add.entity)
        .try_insert(ConnectedAt(Instant::now()));
}

fn record_join(
    join: On<Join>,
    connected: Query<(&ConnectedAt, &ServerSideConnection)>,
    mut times: ResMut<JoinTimes>,
    mut commands: Commands,
) {
    if let Ok((ConnectedAt(at), connection)) = connected.get(join.entity) {
        times
            .0
            .entry(version(connection))
            .or_insert(JOIN_SECONDS)
            .observe(at.elapsed().as_secs_f64());
        commands.entity(join.entity).try_remove::<ConnectedAt>();
    }
}

#[derive(Clone, Copy, Default)]
struct VersionRow {
    traffic: Traffic,
    writing: Duration,
    login: usize,
    configuration: usize,
    game: usize,
}

impl VersionRow {
    fn add_writing(&mut self, queue: Option<&OutboundQueue>) {
        let spent = queue.map_or(Duration::ZERO, OutboundQueue::write_time);
        self.writing = self.writing.saturating_add(spent);
    }
}

type Count = (&'static str, &'static str, fn(&VersionRow) -> u64);

const COUNTS: [Count; 7] = [
    (
        "mcrs_sent_bytes_total",
        "Bytes written to the sockets after the handshake. Status requests are not in it.",
        |row| row.traffic.sent_bytes,
    ),
    (
        "mcrs_received_bytes_total",
        "Bytes read from the sockets after the handshake. Status requests are not in it.",
        |row| row.traffic.received_bytes,
    ),
    (
        "mcrs_sent_frames_total",
        "Frames given to the sockets, after the translation to the version of the client.",
        |row| row.traffic.sent_frames,
    ),
    (
        "mcrs_received_frames_total",
        "Frames read from the sockets, before the translation from the version of the client.",
        |row| row.traffic.received_frames,
    ),
    (
        "mcrs_pooled_batches_total",
        "Outbound batches that the background pool translated, compressed and encrypted.",
        |row| row.traffic.pooled_batches,
    ),
    (
        "mcrs_pooled_bytes_total",
        "Bytes to encrypt, or to compress on a connection without encryption, in the outbound batches that went to the background pool. The count is from before the compression.",
        |row| row.traffic.pooled_bytes,
    ),
    (
        "mcrs_writer_bytes_total",
        "Bytes to encrypt, or to compress on a connection without encryption, in the outbound batches that stayed in the network tasks. The count is from before the compression.",
        |row| row.traffic.writer_bytes,
    ),
];

type Time = (&'static str, &'static str, fn(&VersionRow) -> Duration);

const TIMES: [Time; 3] = [
    (
        "mcrs_packet_write_seconds_total",
        "Time of the server loop to encode and translate the packets of the connections.",
        |row| row.writing,
    ),
    (
        "mcrs_framing_seconds_total",
        "Time of the network tasks and the background pool to translate, compress and encrypt the packets of the connections.",
        |row| row.traffic.framing,
    ),
    (
        "mcrs_pool_wait_seconds_total",
        "Time that the outbound batches waited for the background pool.",
        |row| row.traffic.pool_wait,
    ),
];

#[derive(Resource, Default)]
struct ClosedConnections {
    totals: BTreeMap<&'static str, VersionRow>,
    closing: Vec<ClosingConnection>,
}

struct ClosingConnection {
    version: &'static str,
    traffic: TrafficMeter,
}

fn version(connection: &ServerSideConnection) -> &'static str {
    connection.raw.profile().last_release()
}

fn keep_totals(
    removed: On<Remove<ServerSideConnection>>,
    connections: Query<(&ServerSideConnection, Option<&OutboundQueue>)>,
    mut closed: ResMut<ClosedConnections>,
) {
    let Ok((connection, queue)) = connections.get(removed.entity) else {
        return;
    };
    let version = version(connection);
    closed.totals.entry(version).or_default().add_writing(queue);
    closed.closing.push(ClosingConnection {
        version,
        traffic: connection.raw.traffic(),
    });
}

fn has_closing(closed: Res<ClosedConnections>) -> bool {
    !closed.closing.is_empty()
}

fn settle_closed(mut closed: ResMut<ClosedConnections>) {
    let ClosedConnections { totals, closing } = &mut *closed;
    closing.retain(|ended| {
        let is_final = ended.traffic.is_final();
        if is_final {
            let row = totals.entry(ended.version).or_default();
            row.traffic.add(ended.traffic.read());
        }
        !is_final
    });
}

fn write_connections(
    connections: Query<(
        &ServerSideConnection,
        &ConnectionState,
        Option<&OutboundQueue>,
    )>,
    closed: Res<ClosedConnections>,
    mut versions: Local<BTreeMap<&'static str, VersionRow>>,
    mut page: ResMut<Page>,
) {
    for row in versions.values_mut() {
        *row = VersionRow::default();
    }
    versions.extend(&closed.totals);
    for ended in &closed.closing {
        let row = versions.entry(ended.version).or_default();
        row.traffic.add(ended.traffic.read());
    }
    for (connection, state, queue) in &connections {
        let row = versions.entry(version(connection)).or_default();
        row.traffic.add(connection.raw.traffic().read());
        row.add_writing(queue);
        let count = match state {
            ConnectionState::Game => &mut row.game,
            ConnectionState::Configuration => &mut row.configuration,
            ConnectionState::Handshaking | ConnectionState::Status | ConnectionState::Login => {
                &mut row.login
            }
        };
        *count = count.saturating_add(1);
    }
    let mut open = page.gauge(
        "mcrs_connections",
        "Open connections by the newest release of the protocol and by state.",
    );
    for (version, row) in &*versions {
        for (state, count) in [
            ("login", row.login),
            ("configuration", row.configuration),
            ("game", row.game),
        ] {
            open.sample(&[("version", version), ("state", state)], count);
        }
    }
    for (name, help, value) in COUNTS {
        let mut family = page.counter(name, help);
        for (version, row) in &*versions {
            family.sample(&[("version", version)], value(row));
        }
    }
    for (name, help, value) in TIMES {
        let mut family = page.counter(name, help);
        for (version, row) in &*versions {
            family.sample(&[("version", version)], value(row).as_secs_f64());
        }
    }
}

fn write_sessions(placements: Query<&SessionPlacement>, mut page: ResMut<Page>) {
    let count = |matches: fn(Place) -> bool| {
        placements
            .iter()
            .filter(|placement| matches(placement.place()))
            .count()
    };
    let mut sessions = page.gauge(
        "mcrs_sessions",
        "Player sessions by place. A session that stays outside in_dimension did not finish its join.",
    );
    for (place, count) in [
        ("unplaced", count(|place| place == Place::Unplaced)),
        (
            "preparing",
            count(|place| matches!(place, Place::Preparing(_))),
        ),
        ("joining", count(|place| matches!(place, Place::Joining(_)))),
        (
            "in_dimension",
            count(|place| matches!(place, Place::InDim(_))),
        ),
    ] {
        sessions.sample(&[("place", place)], count);
    }
}

fn write_latency(
    latencies: Query<&Latency>,
    mut sorted: Local<Vec<i32>>,
    times: Res<JoinTimes>,
    mut page: ResMut<Page>,
) {
    sorted.clear();
    sorted.extend(latencies.iter().map(|latency| latency.0));
    sorted.sort_unstable();
    let mut latency = page.gauge(
        "mcrs_latency_seconds",
        "Round trip of a keep-alive over the connected players.",
    );
    for (name, percentile) in [("50", 50), ("95", 95), ("100", 100)] {
        let rank = sorted.len().saturating_mul(percentile).saturating_add(99) / 100;
        if let Some(&millis) = sorted.get(rank.saturating_sub(1)) {
            latency.sample(&[("percentile", name)], f64::from(millis) / 1000.0);
        }
    }
    let mut joins = page.histogram(
        "mcrs_join_seconds",
        "Time from the tick that takes the connection until the server gives the player to its dimension. The count is the number of joins.",
    );
    for (&version, times) in &times.0 {
        joins.buckets(&[("version", version)], times);
    }
}

fn write_ends(
    accepting: Option<Res<Accepting>>,
    telemetry: Option<Res<BridgeTelemetry>>,
    mut page: ResMut<Page>,
) {
    if let Some(accepting) = accepting {
        page.counter(
            "mcrs_accepted_connections_total",
            "Sockets by the outcome of the handshake. The outcome login starts a login and does not finish it.",
        )
        .tally("outcome", &accepting.outcomes());
    }
    if let Some(telemetry) = telemetry {
        page.counter(
            "mcrs_disconnects_total",
            "Connections that ended, by cause, with the refused logins. The cause unspecified is an end that no code explained.",
        )
        .tally("cause", &telemetry.disconnects);
    }
}
