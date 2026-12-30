use bevy_ecs::system::RunSystemOnce;
use bevy_ecs::world::World;
use mcrs_minecraft_dimension_key::registry_keys::Dimension as DimensionKey;
use mcrs_minecraft_engine_dimension::{Dimension, EntityBirths};
use mcrs_minecraft_engine_tick::BirthClock;
use mcrs_minecraft_entity_key::{BirthSequences, BirthSource, EntityUuid};
use mcrs_minecraft_random::WorldSeed;
use mcrs_minecraft_resource::{ResourceKeyBuf, ResourceLocationBuf};
use mcrs_voxel::BlockPos;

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

fn world() -> World {
    let mut world = World::new();
    world.init_resource::<BirthSequences>();
    world.insert_resource(BirthClock(9));
    world.insert_resource(WorldSeed(5));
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
        .run_system_once(move |mut births: EntityBirths| {
            summons
                .iter()
                .map(|source| births.born(source))
                .collect::<Vec<EntityUuid>>()
        })
        .expect("the system runs")
}

#[test]
fn cmp_013_two_summons_of_one_tick_get_two_uuids() {
    let uuids = summon(&mut world(), &SUMMONS);
    assert_ne!(uuids[0], uuids[1], "two spawn points give two UUIDs");
}

#[test]
fn cmp_024_two_systems_that_name_one_source_in_one_tick_get_two_uuids() {
    let mut world = world();
    let block = [BirthSource::Block(BlockPos::new(4, 64, 4))];
    let first = summon(&mut world, &block);
    let second = summon(&mut world, &block);
    assert_ne!(first, second, "one source has one sequence of births");
}
