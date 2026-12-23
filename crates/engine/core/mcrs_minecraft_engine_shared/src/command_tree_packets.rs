use bevy_ecs::resource::Resource;
use bytes::Bytes;
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketPayload, to};
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_protocol::frame::PacketLife;

use crate::PlayerOpLevel;

#[derive(Resource, Clone, Debug)]
pub struct CommandTreePackets {
    by_level: [Bytes; 5],
}

impl CommandTreePackets {
    #[must_use]
    pub const fn new(by_level: [Bytes; 5]) -> Self {
        Self { by_level }
    }

    #[must_use]
    pub fn to_player(
        &self,
        session: PlayerSession,
        op_level: PlayerOpLevel,
    ) -> Option<OutboundPlayerPacket> {
        let packet = self.by_level.get(usize::from(op_level.clamped()))?.clone();
        Some(to(
            session,
            PacketPayload::Commands {
                packet,
                life: PacketLife::Held,
            },
        ))
    }
}
