use glam::DVec3;
use mcrs_minecraft_block::definition::FluidState;
use mcrs_minecraft_block_key::fluid_keys::Fluid;
use mcrs_minecraft_item_equipment::EquipmentSlot;
use mcrs_minecraft_location_predicate::{BakedLocationPredicate, LocationPredicate};
use mcrs_minecraft_nbt::Compound;
use mcrs_minecraft_predicate::{ActiveEffect, EntityPredicate, PredicateScratch};
use mcrs_minecraft_registry_fixtures::{
    RegistryLookup, block_state, corpus, registry_id, sword, test_registries,
};
use mcrs_minecraft_resource_id::Resolve;
use mcrs_test_alloc::{CountingAllocator, allocations};
use mcrs_voxel::BlockPos;

use crate::crowd::{Crowd, Held, Mob, Worn, smoke, tables};

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

fn allocations_during<T>(run: impl FnOnce() -> T) -> (T, usize) {
    let before = allocations();
    let value = run();
    (value, allocations() - before)
}

fn a_match_that_reads_no_block_entity_data_allocates_nothing_after_warm_up() {
    let json = r#"{
        "position": {"y": {"min": 64.0}},
        "block": {"blocks": "minecraft:campfire", "state": {"lit": "true"}},
        "fluid": {"fluids": "minecraft:water"},
        "light": {"light": {"min": 10}}
    }"#;
    let named = serde_json::from_str(json).unwrap();
    let predicate = LocationPredicate::resolve(named, test_registries()).unwrap();
    let predicate =
        BakedLocationPredicate::bake(&predicate, &RegistryLookup, test_registries(), corpus())
            .unwrap();
    let world = Crowd {
        blocks: vec![(
            BlockPos::new(0, 64, 0),
            block_state("minecraft:campfire", &[("lit", "true")]),
        )],
        fluid: Some(FluidState::source_of(Fluid::Water.id())),
        block_light: Some(12),
        sky_light: Some(0),
        sky_light_level: Some(15.0),
        ..Crowd::default()
    };
    let at = DVec3::new(0.5, 64.5, 0.5);
    let smoke = smoke();
    let mut block_entity = Compound::default();
    assert!(
        predicate.matches(&world, at, smoke, &mut block_entity),
        "the world meets each test"
    );

    let (passes, allocations) =
        allocations_during(|| predicate.matches(&world, at, smoke, &mut block_entity));

    assert!(passes, "the world meets each test");
    assert_eq!(allocations, 0, "a match allocated after warm-up");
}

fn an_entity_match_that_reads_no_saved_data_allocates_nothing_after_warm_up() {
    let json = r##"{
        "vehicle": {"entity_type": "minecraft:pig"},
        "passenger": {"entity_tags": {"all_of": ["red"]}},
        "effects": {"minecraft:speed": {"amplifier": 1}},
        "entity_tags": {"any_of": ["blue"], "none_of": ["green"]},
        "equipment": {"mainhand": {"items": "#minecraft:swords", "predicates": {"minecraft:damage": {"durability": {"min": 1}}}}},
        "slots": {"inventory.*": {"items": "#minecraft:swords"}}
    }"##;
    let named = serde_json::from_str(json).unwrap();
    let predicate = EntityPredicate::resolve(named, test_registries())
        .unwrap()
        .bake(test_registries(), corpus(), &RegistryLookup)
        .unwrap();
    let speed = ActiveEffect {
        amplifier: 1,
        duration: 20,
        ambient: false,
        visible: true,
    };
    let world = Crowd {
        mobs: vec![
            Mob {
                living: Some(true),
                effects: vec![(
                    registry_id("minecraft:mob_effect", "minecraft:speed"),
                    speed,
                )],
                tags: Some(vec!["blue".to_owned()]),
                vehicle: Some(1),
                passengers: Some(vec![2]),
                equipment: Some(vec![Worn {
                    slot: EquipmentSlot::MainHand,
                    stack: Some(sword()),
                }]),
                slots: Some(vec![
                    Held {
                        slot: 9,
                        stack: None,
                    },
                    Held {
                        slot: 10,
                        stack: Some(sword()),
                    },
                ]),
                ..Mob::default()
            },
            Mob {
                entity_type: Some(registry_id("minecraft:entity_type", "minecraft:pig")),
                ..Mob::default()
            },
            Mob {
                tags: Some(vec!["red".to_owned()]),
                ..Mob::default()
            },
        ],
        ..Crowd::default()
    };
    let mut scratch = PredicateScratch::default();
    assert!(
        predicate.matches(&world, None, Some(0), tables(), &mut scratch),
        "the crowd meets each test"
    );

    let (passes, allocations) =
        allocations_during(|| predicate.matches(&world, None, Some(0), tables(), &mut scratch));

    assert!(passes, "the crowd meets each test");
    assert_eq!(allocations, 0, "a match allocated after warm-up");
}

#[test]
fn a_match_that_reads_no_saved_data_allocates_nothing_after_warm_up() {
    a_match_that_reads_no_block_entity_data_allocates_nothing_after_warm_up();
    an_entity_match_that_reads_no_saved_data_allocates_nothing_after_warm_up();
}
