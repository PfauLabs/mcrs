use crate::replicated::Replicated;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::{Message, Messages};
use bevy_ecs::system::{Local, Query, Res, ResMut};
use mcrs_engine_tile_delta::EntityEvent;
use mcrs_minecraft_engine_player_state::DepartureRequests;
use mcrs_minecraft_engine_shared::TileEvents;

#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlayerRespawned {
    pub player: Entity,
}

pub(crate) fn publish_player_respawns(
    mut respawned: ResMut<Messages<PlayerRespawned>>,
    mut departing: Local<Vec<PlayerRespawned>>,
    players: Query<&Replicated>,
    departures: Option<Res<DepartureRequests>>,
    mut events: ResMut<TileEvents>,
) {
    for respawned in respawned.drain() {
        if departures
            .as_ref()
            .is_some_and(|departures| departures.destination(respawned.player).is_some())
        {
            departing.push(respawned);
            continue;
        }
        if let Ok(replicated) = players.get(respawned.player) {
            events.push(replicated.tile, replicated.id, EntityEvent::Respawn);
        }
    }
    respawned.write_batch(departing.drain(..));
}
