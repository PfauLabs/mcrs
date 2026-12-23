use bevy_ecs::resource::Resource;
use mcrs_metrics::{Label, Tally};

use crate::disconnect_cause::DisconnectCause;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PacketKind {
    EntityMove,
    PlayerInfo,
    Replication,
    Chunk,
    Other,
}

impl Label<5> for PacketKind {
    const ALL: [Self; 5] = [
        Self::EntityMove,
        Self::PlayerInfo,
        Self::Replication,
        Self::Chunk,
        Self::Other,
    ];

    fn name(self) -> &'static str {
        match self {
            Self::EntityMove => "entity_move",
            Self::PlayerInfo => "player_info",
            Self::Replication => "replication",
            Self::Chunk => "chunk",
            Self::Other => "other",
        }
    }
}

#[derive(Resource, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BridgeTelemetry {
    pub disconnects: Tally<DisconnectCause, 13>,
    pub outbound_messages_consumed_total: u64,
    pub outbound_no_queue_total: u64,
    pub encode_calls_total: u64,
    pub shared_appends_total: u64,
    pub shared_bytes_total: u64,
    pub shared_frames_total: u64,
    pub shared_frame_failures_total: u64,
    pub framed_appends_total: u64,
    pub replication_bytes_total: u64,
    pub packets: Tally<PacketKind, 5>,
}
