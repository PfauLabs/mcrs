use bevy_ecs::resource::Resource;
use mcrs_metrics::{Tally, labels};

use mcrs_minecraft_engine_bus::DisconnectCause;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PacketKind {
    EntityMove,
    PlayerInfo,
    Replication,
    Chunk,
    Other,
}

labels!(PacketKind {
    EntityMove => "entity_move",
    PlayerInfo => "player_info",
    Replication => "replication",
    Chunk => "chunk",
    Other => "other",
});

#[derive(Resource, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BridgeTelemetry {
    pub disconnects: Tally<DisconnectCause, 36>,
    pub outbound_messages_consumed_total: u64,
    pub outbound_undelivered_total: u64,
    pub encode_calls_total: u64,
    pub shared_appends_total: u64,
    pub shared_bytes_total: u64,
    pub shared_frames_total: u64,
    pub shared_frame_failures_total: u64,
    pub framed_appends_total: u64,
    pub frame_waits_total: u64,
    pub replication_bytes_total: u64,
    pub packets: Tally<PacketKind, 5>,
}
