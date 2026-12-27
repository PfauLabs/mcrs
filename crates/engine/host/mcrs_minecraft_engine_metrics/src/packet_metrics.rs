use bevy_app::{App, Last, Plugin};
use bevy_ecs::message::MessageReader;
use bevy_ecs::resource::Resource;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::common_conditions::on_message;
use bevy_ecs::system::{Query, Res, ResMut};
use mcrs_metrics::{Histogram, Page};
use mcrs_minecraft_engine_bridge::{BridgeFrames, FrameWork, OutboundQueue};
use mcrs_minecraft_engine_connection::{BridgeTelemetry, ServerSideConnection};
use mcrs_minecraft_engine_edge::{ColumnPack, EdgeStats, MuxerLink};
use mcrs_minecraft_network::PoolWork;

use crate::exporter::{CollectMetrics, add_page};

pub struct PacketMetricsPlugin;

impl Plugin for PacketMetricsPlugin {
    fn build(&self, app: &mut App) {
        add_page(app);
        app.add_message::<ColumnPack>();
        app.add_message::<FrameWork>();
        app.init_resource::<PoolTimes>();
        app.add_systems(
            Last,
            (
                record_packs.run_if(on_message::<ColumnPack>),
                record_frames.run_if(on_message::<FrameWork>),
            )
                .before(CollectMetrics),
        );
        app.add_systems(
            Last,
            (
                write_telemetry,
                write_frame_cache,
                write_queues,
                write_columns,
                write_pool_times,
            )
                .in_set(CollectMetrics),
        );
    }
}

type WorkSeconds = Histogram<10>;

const WORK_SECONDS: WorkSeconds = Histogram::new([
    0.0005, 0.001, 0.0025, 0.005, 0.0075, 0.01, 0.015, 0.025, 0.05, 0.1,
]);

struct WorkTimes {
    count: u64,
    run: WorkSeconds,
    wait: WorkSeconds,
}

impl Default for WorkTimes {
    fn default() -> Self {
        Self {
            count: 0,
            run: WORK_SECONDS,
            wait: WORK_SECONDS,
        }
    }
}

impl WorkTimes {
    fn observe(&mut self, work: PoolWork) {
        let PoolWork { count, run, wait } = work;
        self.count = self.count.saturating_add(count as u64);
        self.run.observe(run.as_secs_f64());
        self.wait.observe(wait.as_secs_f64());
    }
}

#[derive(Resource, Default)]
struct PoolTimes {
    columns: WorkTimes,
    frames: WorkTimes,
}

fn record_packs(mut packs: MessageReader<ColumnPack>, mut times: ResMut<PoolTimes>) {
    for &ColumnPack(work) in packs.read() {
        times.columns.observe(work);
    }
}

fn record_frames(mut works: MessageReader<FrameWork>, mut times: ResMut<PoolTimes>) {
    for &FrameWork(work) in works.read() {
        times.frames.observe(work);
    }
}

fn write_pool_times(times: Res<PoolTimes>, mut page: ResMut<Page>) {
    let PoolTimes { columns, frames } = &*times;
    for (name, help, count) in [
        (
            "mcrs_packed_columns_total",
            "Columns that the server compressed for the players.",
            columns.count,
        ),
        (
            "mcrs_background_frames_total",
            "Frames that a task of the background pool made.",
            frames.count,
        ),
    ] {
        page.counter(name, help).value(count);
    }
    for (name, help, seconds) in [
        (
            "mcrs_column_pack_seconds",
            "Time to compress one batch of columns.",
            &columns.run,
        ),
        (
            "mcrs_column_pack_wait_seconds",
            "Time that a batch of columns waits for a thread of the background pool.",
            &columns.wait,
        ),
        (
            "mcrs_background_frame_seconds",
            "Time to make the frames of one packet in a background task.",
            &frames.run,
        ),
        (
            "mcrs_background_frame_wait_seconds",
            "Time that a frame task waits for a thread of the background pool.",
            &frames.wait,
        ),
    ] {
        page.histogram(name, help).buckets(&[], seconds);
    }
}

fn write_telemetry(telemetry: Option<Res<BridgeTelemetry>>, mut page: ResMut<Page>) {
    let Some(telemetry) = telemetry else {
        return;
    };
    page.counter(
        "mcrs_packets_total",
        "Packets given to the connections by kind.",
    )
    .tally("kind", &telemetry.packets);
    for (name, help, count) in [
        (
            "mcrs_outbound_messages_total",
            "Outbound messages that the server loop routed.",
            telemetry.outbound_messages_consumed_total,
        ),
        (
            "mcrs_undeliverable_packets_total",
            "Packets that named a player and did not reach them, because the player is not in the world or left it.",
            telemetry.outbound_undelivered_total,
        ),
        (
            "mcrs_encoded_packets_total",
            "Packets that the server loop encoded.",
            telemetry.encode_calls_total,
        ),
        (
            "mcrs_shared_packets_total",
            "Encoded packets that connections share.",
            telemetry.shared_appends_total,
        ),
        (
            "mcrs_shared_packet_bytes_total",
            "Bytes of the encoded packets that connections share, counted for each connection.",
            telemetry.shared_bytes_total,
        ),
        (
            "mcrs_shared_frames_made_total",
            "Compressed frames made for more than one connection.",
            telemetry.shared_frames_total,
        ),
        (
            "mcrs_shared_frames_sent_total",
            "Shared packets that went out as a ready frame.",
            telemetry.framed_appends_total,
        ),
        (
            "mcrs_shared_frame_failures_total",
            "Shared packets that did not make a frame.",
            telemetry.shared_frame_failures_total,
        ),
        (
            "mcrs_frame_waits_total",
            "Times that the queue of a connection stopped for a frame that a background task makes.",
            telemetry.frame_waits_total,
        ),
        (
            "mcrs_replication_bytes_total",
            "Bytes of the entity packets.",
            telemetry.replication_bytes_total,
        ),
    ] {
        page.counter(name, help).value(count);
    }
}

fn write_frame_cache(frames: Option<Res<BridgeFrames>>, mut page: ResMut<Page>) {
    let Some(size) = frames.map(|frames| frames.size()) else {
        return;
    };
    let mut entries = page.gauge(
        "mcrs_frame_cache_entries",
        "Packets and ready frames that the server keeps for the next connections.",
    );
    entries.sample(&[("kind", "packet")], size.packets);
    entries.sample(&[("kind", "frame")], size.frames);
    let mut bytes = page.gauge(
        "mcrs_frame_cache_bytes",
        "Bytes of the kept packets and frames.",
    );
    bytes.sample(&[("kind", "packet")], size.packet_bytes);
    bytes.sample(&[("kind", "frame")], size.frame_bytes);
}

fn write_queues(
    connections: Query<(&OutboundQueue, &ServerSideConnection)>,
    mut page: ResMut<Page>,
) {
    let (mut packets, mut bytes, mut most, mut behind) = (0usize, 0usize, 0usize, 0usize);
    for (queue, connection) in &connections {
        let unsent = connection.raw.unsent_bytes();
        packets = packets.saturating_add(queue.total_len());
        bytes = bytes.saturating_add(unsent);
        most = most.max(unsent);
        behind = behind.saturating_add(usize::from(unsent > 0));
    }
    for (name, help, value) in [
        (
            "mcrs_queued_packets",
            "Packets in the queues of all connections.",
            packets,
        ),
        (
            "mcrs_unsent_bytes",
            "Bytes that wait for a place in the writers of the connections. The few batches that a writer holds do not count.",
            bytes,
        ),
        (
            "mcrs_unsent_bytes_max",
            "The most bytes that wait for a place in one writer. The server closes the connection at 256 MiB.",
            most,
        ),
        (
            "mcrs_connections_behind",
            "Connections whose writer is full, because the socket does not take the bytes in time.",
            behind,
        ),
    ] {
        page.gauge(name, help).value(value);
    }
}

fn write_columns(
    link: Option<ResMut<MuxerLink>>,
    stats: Option<Res<EdgeStats>>,
    mut page: ResMut<Page>,
) {
    if let Some(mut link) = link {
        link.measure();
    }
    let Some(stats) = stats else {
        return;
    };
    for (name, help, value) in [
        (
            "mcrs_column_viewers",
            "Players that receive columns.",
            stats.viewers,
        ),
        (
            "mcrs_queued_columns",
            "Columns in view that no player asked a dimension for yet, over all players.",
            stats.queued_columns,
        ),
        (
            "mcrs_awaited_columns",
            "Columns that players wait for, over all players.",
            stats.awaited_columns,
        ),
        (
            "mcrs_column_streams",
            "Columns that at least one player sees.",
            stats.streams,
        ),
        (
            "mcrs_column_cache_entries",
            "Encoded columns that the server keeps.",
            stats.versions,
        ),
        (
            "mcrs_column_cache_bytes",
            "Bytes of the kept encoded columns. The limit is 64 MiB and does not cover ready frames.",
            stats.version_bytes,
        ),
    ] {
        page.gauge(name, help).value(value);
    }
}
