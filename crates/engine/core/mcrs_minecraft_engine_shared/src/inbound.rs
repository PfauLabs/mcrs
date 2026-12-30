use crate::game_profile::GameProfile;
use crate::persisted_registry::PersistedSnapshot;
use bevy_ecs::message::Message;
use bevy_ecs::resource::Resource;
use bytes::Bytes;
use mcrs_minecraft_engine_packet_events::Trigger;
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_network::Instant;
use mcrs_minecraft_resource::ResourceKeyBuf;
use std::sync::Arc;

#[derive(Clone, Debug)]
pub struct InboundPlayerPacket {
    pub session: PlayerSession,
    pub id: i32,
    pub data: Bytes,
    pub trigger: Trigger,
    pub arrival: Instant,
}

#[derive(Resource, Debug, Default)]
pub struct InboundPackets(pub Vec<InboundPlayerPacket>);

#[derive(Message, Clone, Debug)]
pub struct InboundPlayerSpawn {
    pub session: PlayerSession,
    pub profile: GameProfile,
    pub snapshot: PersistedSnapshot,
    pub dimensions: Arc<[ResourceKeyBuf<mcrs_minecraft_dimension_key::registry_keys::Dimension>]>,
}

#[derive(Message, Clone, Debug)]
pub struct InboundPlayerDespawn {
    pub session: PlayerSession,
}

#[derive(Message, Clone, Debug)]
pub struct OutboundPlayerLeft {
    pub session: PlayerSession,
}

#[derive(Message, Clone, Debug)]
pub struct OutboundPlayerReleased {
    pub session: PlayerSession,
}
