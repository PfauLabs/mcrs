use crate::replicated::Replicated;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::{Message, MessageReader};
use bevy_ecs::system::{Query, Res, ResMut};
use mcrs_engine_tile_delta::EntityEvent;
use mcrs_minecraft_engine_player_state::DepartureRequests;
use mcrs_minecraft_engine_shared::TileEvents;

#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlayerRespawned {
    pub player: Entity,
}

pub(crate) fn publish_player_respawns(
    mut respawned: MessageReader<PlayerRespawned>,
    players: Query<&Replicated>,
    departures: Option<Res<DepartureRequests>>,
    mut events: ResMut<TileEvents>,
) {
    for respawned in respawned.read() {
        if departures
            .as_ref()
            .is_some_and(|departures| departures.destination(respawned.player).is_some())
        {
            continue;
        }
        if let Ok(replicated) = players.get(respawned.player) {
            events.push(replicated.tile, replicated.id, EntityEvent::Respawn);
        }
    }
}
