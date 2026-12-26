use alloc::boxed::Box;
use mcrs_minecraft_protocol_clientbound::clientbound::{ClientboundGameEvent, ClientboundRespawn};
use mcrs_minecraft_protocol_clientbound::{GameEventKind, KeptPlayerData};
use mcrs_minecraft_protocol_field::player::PlayerSpawnInfo;

use mcrs_minecraft_engine_bus::PacketPayload;

#[must_use]
pub fn respawn_packet(player_spawn_info: PlayerSpawnInfo, kept: KeptPlayerData) -> PacketPayload {
    PacketPayload::Respawn(Box::new(ClientboundRespawn {
        player_spawn_info,
        data_to_keep: kept,
    }))
}

#[must_use]
pub(crate) const fn level_load_start() -> PacketPayload {
    PacketPayload::GameEvent(ClientboundGameEvent {
        game_event: GameEventKind::LevelChunksLoadStart,
    })
}
