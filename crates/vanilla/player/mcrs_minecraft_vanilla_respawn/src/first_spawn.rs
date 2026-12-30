use core::iter;
use core::task::Poll;

use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::system::{Commands, Query};
use mcrs_minecraft_engine_channel::{ChooseSpawn, SpawnChosen};
use mcrs_voxel::{BlockPos, ColumnPos};

use crate::spawn_site::SpawnSite;

#[derive(Component, Clone, Copy, Debug)]
pub(crate) struct FirstSpawnSearch(ChooseSpawn);

pub(crate) fn begin_first_spawn_search(
    mut asks: MessageReader<ChooseSpawn>,
    mut commands: Commands,
) {
    for &ask in asks.read() {
        commands.spawn(FirstSpawnSearch(ask));
    }
}

pub(crate) fn search_first_spawn(
    searches: Query<(Entity, &FirstSpawnSearch)>,
    site: SpawnSite,
    mut chosen: MessageWriter<SpawnChosen>,
    mut commands: Commands,
) {
    for (search, &FirstSpawnSearch(ask)) in &searches {
        if let Poll::Ready(pos) = first_spawn(ask, &site) {
            chosen.write(SpawnChosen { pos });
            commands.entity(search).despawn();
        }
    }
}

fn first_spawn(ask: ChooseSpawn, site: &SpawnSite) -> Poll<BlockPos> {
    for column in tested_columns(ask.column) {
        match site.first_spawn_in(column, ask.height) {
            Poll::Ready(None) => {}
            Poll::Ready(Some(pos)) => return Poll::Ready(pos),
            Poll::Pending => return Poll::Pending,
        }
    }
    Poll::Ready(ask.fallback)
}

fn tested_columns(start: ColumnPos) -> impl Iterator<Item = ColumnPos> {
    iter::once(start)
}
