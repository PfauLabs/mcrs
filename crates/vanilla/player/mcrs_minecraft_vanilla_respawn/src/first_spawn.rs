use core::iter;
use core::task::Poll;

use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::system::{Commands, Query};
use mcrs_minecraft_engine_channel::{ChooseSpawn, SpawnChosen};
use mcrs_minecraft_engine_column_lifecycle::{ColumnTicket, HotTicket};
use mcrs_voxel::{BlockPos, ColumnPos};

use crate::spawn_site::SpawnSite;

const TESTED_RADIUS: i32 = 5;

#[derive(Component, Clone, Copy, Debug)]
pub(crate) struct FirstSpawnSearch {
    ask: ChooseSpawn,
    tested: usize,
}

#[derive(Clone, Copy, Debug)]
enum SearchStep {
    Chosen(BlockPos),
    Waits(ColumnPos),
}

impl FirstSpawnSearch {
    fn advance(&mut self, site: &SpawnSite) -> SearchStep {
        for column in tested_columns(self.ask.column).skip(self.tested) {
            match site.first_spawn_in(column, self.ask.top) {
                Poll::Ready(Some(pos)) => return SearchStep::Chosen(pos),
                Poll::Ready(None) => self.tested += 1,
                Poll::Pending => return SearchStep::Waits(column),
            }
        }
        SearchStep::Chosen(self.ask.fallback)
    }
}

pub(crate) fn begin_first_spawn_search(
    mut asks: MessageReader<ChooseSpawn>,
    mut commands: Commands,
) {
    for &ask in asks.read() {
        let search = FirstSpawnSearch { ask, tested: 0 };
        commands.spawn((search, HotTicket::new(ask.column, 0)));
    }
}

pub(crate) fn search_first_spawn(
    mut searches: Query<(Entity, &mut FirstSpawnSearch, &mut HotTicket)>,
    site: SpawnSite,
    mut chosen: MessageWriter<SpawnChosen>,
    mut tickets: MessageWriter<ColumnTicket>,
    mut commands: Commands,
) {
    for (entity, mut search, mut held) in &mut searches {
        match search.advance(&site) {
            SearchStep::Chosen(pos) => {
                chosen.write(SpawnChosen { pos });
                commands.entity(entity).despawn();
            }
            SearchStep::Waits(column) => {
                let start = search.ask.column;
                let wanted = HotTicket::new(start, start.chebyshev_distance(column));
                if *held != wanted {
                    held.move_to(wanted, &mut tickets);
                }
            }
        }
    }
}

pub(crate) fn tested_columns(start: ColumnPos) -> impl Iterator<Item = ColumnPos> {
    iter::once((0, 0))
        .chain((1..=TESTED_RADIUS).flat_map(ring))
        .filter_map(move |(x, z)| {
            Some(ColumnPos::new(
                start.x.checked_add(x)?,
                start.z.checked_add(z)?,
            ))
        })
}

fn ring(k: i32) -> impl Iterator<Item = (i32, i32)> {
    let rising = || 1 - k..=k;
    let falling = || (-k..k).rev();
    (rising().map(move |z| (k, z)))
        .chain(falling().map(move |x| (x, k)))
        .chain(falling().map(move |z| (-k, z)))
        .chain(rising().map(move |x| (x, -k)))
}
