use bevy_ecs::resource::Resource;
use mcrs_minecraft_protocol::PacketKind;

#[derive(Resource, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BridgeTelemetry {
    pub kick_overflow_total: u64,
    pub kick_flood_total: u64,
    pub outbound_messages_consumed_total: u64,
    pub outbound_no_queue_total: u64,
    pub encode_calls_total: u64,
    pub shared_appends_total: u64,
    pub shared_bytes_total: u64,
    pub shared_frames_total: u64,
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
