use crate::replicated::Replicated;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::{Message, MessageReader};
use bevy_ecs::system::{Query, ResMut};
use mcrs_engine_tile_delta::EntityEvent;
use mcrs_minecraft_engine_shared::TileEvents;

#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlayerRespawned {
    pub player: Entity,
}

pub(crate) fn publish_player_respawns(
    mut respawned: MessageReader<PlayerRespawned>,
    players: Query<&Replicated>,
    mut events: ResMut<TileEvents>,
) {
    for respawned in respawned.read() {
        if let Ok(replicated) = players.get(respawned.player) {
            events.push(replicated.tile, replicated.id, EntityEvent::Respawn);
        }
    }
}
