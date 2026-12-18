use bevy_ecs::resource::Resource;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PacketKind {
    EntityMove,
    PlayerInfo,
    Replication,
    Chunk,
    Other,
}

impl PacketKind {
    pub const ALL: [Self; 5] = [
        Self::EntityMove,
        Self::PlayerInfo,
        Self::Replication,
        Self::Chunk,
        Self::Other,
    ];

    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::EntityMove => "move",
            Self::PlayerInfo => "player info",
            Self::Replication => "muxer",
            Self::Chunk => "chunk",
            Self::Other => "other",
        }
    }
}

#[derive(Resource, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BridgeTelemetry {
    pub kick_overflow_total: u64,
    pub kick_flood_total: u64,
    pub socket_lost_total: u64,
    pub session_ended_total: u64,
    pub outbound_messages_consumed_total: u64,
    pub outbound_no_queue_total: u64,
    pub encode_calls_total: u64,
    pub shared_appends_total: u64,
    pub shared_bytes_total: u64,
    pub shared_frames_total: u64,
    pub shared_frame_failures_total: u64,
    pub framed_appends_total: u64,
    pub replication_bytes_total: u64,
    pub packets: PacketKinds,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PacketKinds([u64; PacketKind::ALL.len()]);

impl PacketKinds {
    pub fn count(&mut self, kind: PacketKind) {
        self.add(kind, 1);
    }

    pub fn add(&mut self, kind: PacketKind, packets: u64) {
        if let Some(slot) = self.0.get_mut(kind as usize) {
            *slot = slot.saturating_add(packets);
        }
    }

    #[must_use]
    pub fn get(&self, kind: PacketKind) -> u64 {
        self.0.get(kind as usize).copied().unwrap_or(0)
    }
}
