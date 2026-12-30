use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::observer::On;
use bevy_ecs::query::With;
use bevy_ecs::system::{Commands, Query, Res};
use mcrs_minecraft_engine_column_lifecycle::{ColumnTicket, HotTicket};
use mcrs_minecraft_engine_player_state::{
    Arrival, ArrivalSpot, DepartureRequests, EnterLevel, EntityTeleported, PlayerRequest,
};

use crate::prepare_joins::hold_spawn;
use crate::spawn_site::{ArrivedSpawn, SpawnSite};

#[derive(Component, Clone, Copy, Debug, Default)]
#[component(storage = "SparseSet")]
pub(crate) struct PendingSpawnSearch;

#[derive(Component, Debug)]
pub(crate) struct SearchedSpawn;

pub(crate) fn search_for_arrivals(mut entries: MessageReader<EnterLevel>, mut commands: Commands) {
    for entry in entries.read() {
        if entry.arrival.spot() == ArrivalSpot::WorldSpawn {
            commands.entity(entry.player).try_insert(PendingSpawnSearch);
        }
    }
}

pub(crate) fn cancel_spawn_search(teleported: On<EntityTeleported>, mut commands: Commands) {
    if teleported.spot == ArrivalSpot::Exact
        && let Ok(mut player) = commands.get_entity(teleported.entity)
    {
        player.try_remove::<PendingSpawnSearch>();
    }
}

pub(crate) fn hold_searched_spawn(
    searching: Query<(), With<PendingSpawnSearch>>,
    site: SpawnSite,
    held: Query<(Entity, &mut HotTicket), With<SearchedSpawn>>,
    tickets: MessageWriter<ColumnTicket>,
    commands: Commands,
) {
    let wanted = (!searching.is_empty()).then(|| site.spawn_hold()).flatten();
    hold_spawn(SearchedSpawn, wanted, held, tickets, commands);
}

pub(crate) fn finish_spawn_searches(
    players: Query<Entity, With<PendingSpawnSearch>>,
    site: SpawnSite,
    departures: Option<Res<DepartureRequests>>,
    mut placements: MessageWriter<PlayerRequest>,
    mut commands: Commands,
) {
    let arrived = site.arrived_spawn();
    if let ArrivedSpawn::Waiting = arrived {
        return;
    }
    let departs = |player| {
        departures
            .as_ref()
            .is_some_and(|departures| departures.destination(player).is_some())
    };
    for player in players.iter().filter(|&player| !departs(player)) {
        if let ArrivedSpawn::At(spawn) = arrived {
            placements.write(PlayerRequest::place(player, Arrival::absolute(spawn)));
        }
        commands.entity(player).try_remove::<PendingSpawnSearch>();
    }
}
