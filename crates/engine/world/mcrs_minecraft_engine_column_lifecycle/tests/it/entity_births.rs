use std::num::NonZeroU32;

use bevy_ecs::system::RunSystemOnce;
use bevy_ecs::world::World;
use mcrs_engine_cell::CellIndex;
use mcrs_minecraft_dimension_key::registry_keys::Dimension as DimensionKey;
use mcrs_minecraft_engine_column_lifecycle::{OwnedColumns, region_partition};
use mcrs_minecraft_engine_dimension::{Dimension, EntityBirths};
use mcrs_minecraft_engine_tick::BirthClock;
use mcrs_minecraft_entity_key::{BirthSequences, BirthSource, EntityUuid};
use mcrs_minecraft_random::WorldSeed;
use mcrs_minecraft_resource::{ResourceKeyBuf, ResourceLocationBuf};
use mcrs_voxel::{BlockPos, ColumnPos};

const SUMMONS: [BirthSource; 2] = [
    BirthSource::Command {
        spawn: BlockPos::new(4, 64, 4),
        source: BlockPos::new(1, 64, 1),
    },
    BirthSource::Command {
        spawn: BlockPos::new(8, 64, 8),
        source: BlockPos::new(600, 64, 1),
    },
];

fn world(cell: Option<u32>) -> World {
    let mut world = World::new();
    world.insert_resource(BirthClock(9));
    world.insert_resource(WorldSeed(5));
    if let (Some(cell), Some(cells)) = (cell, NonZeroU32::new(2)) {
        world.insert_resource(OwnedColumns::new(region_partition(cells), CellIndex(cell)));
    }
    let location = ResourceLocationBuf::read("minecraft:overworld").expect("a valid key");
    world.spawn((
        Dimension,
        ResourceKeyBuf::<DimensionKey>::from_location(location),
    ));
    world
}

fn summon(world: &mut World, summons: &[BirthSource]) -> Vec<EntityUuid> {
    let summons = summons.to_vec();
    world
        .run_system_once(move |births: EntityBirths| {
            let mut sequences = BirthSequences::default();
            summons
                .iter()
                .map(|source| births.born(source, sequences.next(births.tick(), source)))
                .collect::<Vec<EntityUuid>>()
        })
        .expect("the system runs")
}

#[test]
fn cmp_013_024_summons_of_one_tick_keep_uuids_across_layouts() {
    let one_cell = summon(&mut world(None), &SUMMONS);
    assert_ne!(one_cell[0], one_cell[1], "two spawn points give two UUIDs");
    let two_cells: Vec<EntityUuid> = [0, 1]
        .into_iter()
        .zip(&SUMMONS)
        .flat_map(|(cell, source)| {
            let mut world = world(Some(cell));
            if let BirthSource::Command { source: at, .. } = source {
                let owned = world.resource::<OwnedColumns>();
                assert!(
                    owned.owns(ColumnPos::from(*at)),
                    "cell {cell} runs the command"
                );
            }
            summon(&mut world, &[*source])
        })
        .collect();
    assert_ne!(two_cells[0], two_cells[1], "two cells give two UUIDs");
    assert_eq!(
        one_cell, two_cells,
        "the cell layout does not change a UUID"
    );
}
