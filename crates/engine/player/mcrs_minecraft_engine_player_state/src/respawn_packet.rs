use mcrs_minecraft_dimension_key::registry_keys::{Dimension as DimensionKey, DimensionType};
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_protocol_clientbound::GameEventKind;
use mcrs_minecraft_protocol_clientbound::clientbound::{ClientboundGameEvent, ClientboundRespawn};
use mcrs_minecraft_protocol_field::player::PlayerSpawnInfo;
use mcrs_minecraft_resource::ResourceKeyBuf;
use mcrs_minecraft_resource_id::Id;

use mcrs_minecraft_engine_bus::PacketPayload;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeptPlayerData {
    Nothing,
    AttributesAndEntityData,
}

impl KeptPlayerData {
    const fn bits(self) -> u8 {
        match self {
            Self::Nothing => 0x00,
            Self::AttributesAndEntityData => 0x03,
        }
    }
}

#[must_use]
pub fn respawn_packet(
    dimension_type: Id<DimensionType>,
    dimension: ResourceKeyBuf<DimensionKey>,
    game_mode: GameMode,
    kept: KeptPlayerData,
) -> PacketPayload {
    PacketPayload::Respawn(ClientboundRespawn {
        player_spawn_info: PlayerSpawnInfo::new(dimension_type, dimension, game_mode),
        data_to_keep: kept.bits(),
    })
}

#[must_use]
pub const fn level_load_start() -> PacketPayload {
    PacketPayload::GameEvent(ClientboundGameEvent {
        game_event: GameEventKind::LevelChunksLoadStart,
    })
}
