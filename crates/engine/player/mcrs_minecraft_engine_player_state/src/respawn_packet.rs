use alloc::boxed::Box;
use mcrs_minecraft_dimension_key::registry_keys::{Dimension as DimensionKey, DimensionType};
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_protocol_clientbound::clientbound::{ClientboundGameEvent, ClientboundRespawn};
use mcrs_minecraft_protocol_clientbound::{GameEventKind, KeptPlayerData};
use mcrs_minecraft_protocol_field::player::PlayerSpawnInfo;
use mcrs_minecraft_resource::ResourceKeyBuf;
use mcrs_minecraft_resource_id::Id;

use mcrs_minecraft_engine_bus::PacketPayload;

#[must_use]
pub fn respawn_packet(
    dimension_type: Id<DimensionType>,
    dimension: ResourceKeyBuf<DimensionKey>,
    game_mode: GameMode,
    kept: KeptPlayerData,
    sea_level: i32,
) -> PacketPayload {
    PacketPayload::Respawn(Box::new(ClientboundRespawn {
        player_spawn_info: PlayerSpawnInfo::new(dimension_type, dimension, game_mode, sea_level),
        data_to_keep: kept,
    }))
}

#[must_use]
pub(crate) const fn level_load_start() -> PacketPayload {
    PacketPayload::GameEvent(ClientboundGameEvent {
        game_event: GameEventKind::LevelChunksLoadStart,
    })
}
