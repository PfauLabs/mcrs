use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageWriter;
use bevy_ecs::observer::On;
use bevy_ecs::query::With;
use bevy_ecs::system::{Commands, Query, Res};
use bevy_ecs::world::World;
use mcrs_minecraft_engine_column_lifecycle::{ColumnTicket, HotTicket};
use mcrs_minecraft_engine_player_state::{
    Arrival, DepartureRequests, EntityTeleported, PlayerRequest,
};
use mcrs_minecraft_engine_shared::{CaptureCause, PersistedError};
use mcrs_minecraft_nbt::nbt_tag::NbtTag;

use crate::prepare_joins::hold_spawn;
use crate::spawn_site::{ArrivedSpawn, SpawnSite};

#[derive(Component, Clone, Copy, Debug, Default)]
#[component(storage = "SparseSet")]
pub(crate) struct PendingSpawnSearch;

#[derive(Component, Debug)]
pub(crate) struct SearchedSpawn;

pub(crate) const PENDING_SPAWN_SEARCH_KEYS: &[&str] = &["mcrs:pending_spawn_search"];

pub(crate) fn capture_pending_spawn_search(
    world: &World,
    player: Entity,
    _: CaptureCause,
) -> Result<Option<NbtTag>, PersistedError> {
    Ok(world
        .get::<PendingSpawnSearch>(player)
        .map(|_| NbtTag::Byte(1)))
}

pub(crate) fn apply_pending_spawn_search(
    world: &mut World,
    player: Entity,
    _: &NbtTag,
) -> Result<(), PersistedError> {
    if let Ok(mut player) = world.get_entity_mut(player) {
        player.insert(PendingSpawnSearch);
    }
    Ok(())
}

pub(crate) fn cancel_spawn_search(teleported: On<EntityTeleported>, mut commands: Commands) {
    if let Ok(mut player) = commands.get_entity(teleported.entity) {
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
