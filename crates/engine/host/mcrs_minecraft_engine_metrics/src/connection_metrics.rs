use std::time::{Duration, Instant};

use bevy_app::{App, Last, Plugin};
use bevy_ecs::component::Component;
use bevy_ecs::lifecycle::{Add, Remove};
use bevy_ecs::observer::On;
use bevy_ecs::query::Changed;
use bevy_ecs::resource::Resource;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::common_conditions::{any_match_filter, resource_exists};
use bevy_ecs::system::{Commands, Local, Query, Res, ResMut};
use mcrs_metrics::{Histogram, Page};
use mcrs_minecraft_engine_bridge::{Latency, OutboundQueue, SessionConnection};
use mcrs_minecraft_engine_connection::{Accepting, BridgeTelemetry, ServerSideConnection};
use mcrs_minecraft_engine_login::LoginRefusals;
use mcrs_minecraft_engine_session::{Place, SessionPlacement};
use mcrs_minecraft_protocol::ConnectionState;

use crate::exporter::CollectMetrics;

pub struct ConnectionMetricsPlugin;

impl Plugin for ConnectionMetricsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ClosedConnections>();
        app.init_resource::<JoinTimes>();
        app.add_observer(start_join_clock);
        app.add_observer(keep_totals);
        app.add_systems(
            Last,
            record_joins.run_if(any_match_filter::<Changed<SessionPlacement>>),
        );
        app.add_systems(
            Last,
            (write_connections, write_sessions, write_latency, write_ends)
                .in_set(CollectMetrics)
                .run_if(resource_exists::<Page>),
        );
    }
}

#[derive(Component)]
struct ConnectedAt(Instant);

#[derive(Resource)]
struct JoinTimes(Histogram<9>);

impl Default for JoinTimes {
    fn default() -> Self {
        Self(Histogram::new([
            0.05, 0.1, 0.25, 0.5, 1.0, 2.5, 5.0, 10.0, 30.0,
        ]))
    }
}

fn start_join_clock(add: On<Add<ServerSideConnection>>, mut commands: Commands) {
    commands
        .entity(add.entity)
        .try_insert(ConnectedAt(Instant::now()));
}

fn record_joins(
    placed: Query<(&SessionPlacement, &SessionConnection), Changed<SessionPlacement>>,
    connected: Query<&ConnectedAt>,
    mut times: ResMut<JoinTimes>,
    mut commands: Commands,
) {
    for (placement, connection) in &placed {
        let connection = connection.entity();
        if let (Place::InDim(_), Ok(ConnectedAt(at))) =
            (placement.place(), connected.get(connection))
        {
            times.0.observe(at.elapsed().as_secs_f64());
            commands.entity(connection).try_remove::<ConnectedAt>();
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Totals {
    sent_bytes: u64,
    received_bytes: u64,
    framing: Duration,
    writing: Duration,
}

impl Totals {
    fn add(&mut self, connection: &ServerSideConnection, queue: Option<&OutboundQueue>) {
        let traffic = connection.raw.traffic();
        self.sent_bytes = self.sent_bytes.saturating_add(traffic.sent.bytes);
        self.received_bytes = self.received_bytes.saturating_add(traffic.received_bytes);
        self.framing = self.framing.saturating_add(traffic.sent.framing);
        self.writing = self
            .writing
            .saturating_add(queue.map_or(Duration::ZERO, OutboundQueue::write_time));
    }
}

#[derive(Clone, Copy, Default)]
struct VersionRow {
    version: &'static str,
    totals: Totals,
    login: usize,
    configuration: usize,
    game: usize,
}

#[derive(Resource, Default)]
struct ClosedConnections(Vec<VersionRow>);

fn row<'a>(rows: &'a mut Vec<VersionRow>, version: &'static str) -> Option<&'a mut VersionRow> {
    let at = rows
        .iter()
        .position(|row| row.version == version)
        .unwrap_or_else(|| {
            rows.push(VersionRow {
                version,
                ..VersionRow::default()
            });
            rows.len().saturating_sub(1)
        });
    rows.get_mut(at)
}

fn version(connection: &ServerSideConnection) -> &'static str {
    connection.raw.profile().last_release()
}

fn keep_totals(
    removed: On<Remove<ServerSideConnection>>,
    connections: Query<(&ServerSideConnection, Option<&OutboundQueue>)>,
    mut closed: ResMut<ClosedConnections>,
) {
    if let Ok((connection, queue)) = connections.get(removed.entity)
        && let Some(row) = row(&mut closed.0, version(connection))
    {
        row.totals.add(connection, queue);
    }
}

fn write_connections(
    connections: Query<(
        &ServerSideConnection,
        &ConnectionState,
        Option<&OutboundQueue>,
    )>,
    closed: Res<ClosedConnections>,
    mut versions: Local<Vec<VersionRow>>,
    mut page: ResMut<Page>,
) {
    versions.clear();
    versions.extend_from_slice(&closed.0);
    for (connection, state, queue) in &connections {
        let Some(row) = row(&mut versions, version(connection)) else {
            continue;
        };
        row.totals.add(connection, queue);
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
    for row in &*versions {
        for (state, count) in [
            ("login", row.login),
            ("configuration", row.configuration),
            ("game", row.game),
        ] {
            open.sample(&[("version", row.version), ("state", state)], count);
        }
    }
    let mut sent = page.counter("mcrs_sent_bytes_total", "Bytes written to the sockets.");
    for row in &*versions {
        sent.sample(&[("version", row.version)], row.totals.sent_bytes);
    }
    let mut received = page.counter("mcrs_received_bytes_total", "Bytes read from the sockets.");
    for row in &*versions {
        received.sample(&[("version", row.version)], row.totals.received_bytes);
    }
    let mut writing = page.counter(
        "mcrs_packet_write_seconds_total",
        "Time of the server loop to encode and translate the packets of the connections.",
    );
    for row in &*versions {
        writing.sample(
            &[("version", row.version)],
            row.totals.writing.as_secs_f64(),
        );
    }
    let mut framing = page.counter(
        "mcrs_framing_seconds_total",
        "Time of the network tasks to translate, compress and encrypt the packets of the connections.",
    );
    for row in &*versions {
        framing.sample(
            &[("version", row.version)],
            row.totals.framing.as_secs_f64(),
        );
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
    let last = sorted.len().saturating_sub(1);
    let mut latency = page.gauge(
        "mcrs_latency_seconds",
        "Round trip of a keep-alive over the connected players.",
    );
    for (percentile, at) in [
        ("50", last / 2),
        ("95", last.saturating_mul(95) / 100),
        ("100", last),
    ] {
        if let Some(&millis) = sorted.get(at) {
            latency.sample(&[("percentile", percentile)], f64::from(millis) / 1000.0);
        }
    }
    page.histogram(
        "mcrs_join_seconds",
        "Time from the handshake to the first tick of the dimension that has the player.",
    )
    .buckets(&[], &times.0);
}

fn write_ends(
    accepting: Option<Res<Accepting>>,
    refusals: Option<Res<LoginRefusals>>,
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
    if let Some(refusals) = refusals {
        page.counter("mcrs_login_refusals_total", "Refused logins by cause.")
            .tally("cause", &refusals.0);
    }
    if let Some(telemetry) = telemetry {
        page.counter(
            "mcrs_disconnects_total",
            "Connections that the peer closed or that ended by a fault, by cause. Kicks by a command, refused logins and the shutdown are not counted.",
        )
        .tally("cause", &telemetry.disconnects);
    }
}
