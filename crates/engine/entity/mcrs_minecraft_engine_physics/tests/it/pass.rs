use std::collections::BTreeMap;

use bevy_ecs::entity::Entity;
use glam::DVec3;
use mcrs_minecraft_body_grid::BodyGrid;
use mcrs_minecraft_collision_query::GridRow;
use mcrs_minecraft_engine_entity::BodyRotation;
use mcrs_minecraft_engine_entity_motion::BodyStart;
use mcrs_minecraft_engine_entity_motion::Gait;
use mcrs_minecraft_engine_entity_motion::Kinematics;
use mcrs_minecraft_engine_entity_motion::NoGravity;
use mcrs_minecraft_engine_entity_motion::Travel;
use mcrs_minecraft_engine_entity_motion_state::MotionHold;
use mcrs_minecraft_engine_entity_motion_state::MotionId;
use mcrs_minecraft_engine_physics_fixtures::TestScene;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_key::TileKey;
use mcrs_minecraft_entity_tick::RestState;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_motion_state::Steering;

const TICKS: u64 = 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SpawnOrder {
    Forward,
    Reverse,
}

fn dense_scene(order: SpawnOrder) -> TestScene {
    let mut scene = TestScene::new(2, 400, 400, 7);
    if order == SpawnOrder::Reverse {
        let world = scene.app.world_mut();
        let mut query = world.query::<(
            Entity,
            &EntityUuid,
            Kinematics,
            Option<&BodyRotation>,
            &NoGravity,
            &Travel,
            Option<&Gait>,
            &EntityType,
            &MotionId,
            Option<&Steering>,
        )>();
        let mut found: Vec<_> = query
            .iter(world)
            .map(
                |(
                    entity,
                    key,
                    kinematics,
                    rotation,
                    no_gravity,
                    travel,
                    gait,
                    kind,
                    id,
                    steering,
                )| {
                    let start = BodyStart {
                        body: kinematics.state(),
                        orientation: rotation
                            .map(|it| kinematics.orientation(it))
                            .unwrap_or_default(),
                        travel: travel.state(),
                        gait: gait.map(|it| *it.state()).unwrap_or_default(),
                        no_gravity: no_gravity.0,
                    };
                    (entity, *key, start, *kind, id.0, steering.copied())
                },
            )
            .collect();
        found.sort_by_key(|(_, key, _, _, _, _)| std::cmp::Reverse(*key));
        for &(entity, ..) in &found {
            scene.app.world_mut().despawn(entity);
        }
        for (_, key, start, kind, id, steering) in found {
            let entity = scene.spawn(id, key, start, kind);
            if let Some(steering) = steering {
                scene.app.world_mut().entity_mut(entity).insert(steering);
            }
        }
    }
    scene
}

fn push_impulses(scene: &mut TestScene) {
    let mut tiles: BTreeMap<TileKey, Vec<Entity>> = BTreeMap::new();
    for (entity, _, state) in scene.states() {
        let targets = tiles.entry(TileKey::at(state.position)).or_default();
        if targets.len() < 3 {
            targets.push(entity);
        }
    }
    for &target in tiles.values().flatten() {
        for step in [1.0, 2.0] {
            scene.velocity_mut(target).expect("a body").0 +=
                DVec3::new(0.1 / 3.0, 0.0, 0.07 * step);
        }
    }
}

fn run(mut scene: TestScene) -> (String, TestScene) {
    for tick in 0..TICKS {
        if tick % 10 == 3 {
            push_impulses(&mut scene);
        }
        scene.step();
    }
    let states = scene.states();
    let hosts: BTreeMap<EntityUuid, u64> = (states.iter())
        .map(|&(entity, key, _)| (key, entity.to_bits()))
        .collect();
    let states: Vec<_> = (states.into_iter())
        .map(|(entity, key, state)| (key, state, scene.orientation(entity), scene.rest(entity)))
        .collect();
    let grid = scene.app.world().resource::<BodyGrid>();
    let mut tiles: Vec<TileKey> = (states.iter())
        .map(|(_, state, _, _)| TileKey::at(state.position))
        .collect();
    tiles.sort_unstable();
    tiles.dedup();
    let mut rows: Vec<Vec<GridRow>> = (tiles.iter())
        .map(|&tile| grid.tile(tile).rows().to_vec())
        .collect();
    for row in rows.iter_mut().flatten() {
        assert_eq!(
            Some(&row.host),
            hosts.get(&row.key),
            "a row names the entity of its body"
        );
        row.host = 0;
    }
    (format!("{states:?}\n{rows:?}"), scene)
}

#[test]
fn inv_015_the_pass_gives_the_same_state_for_each_spawn_order() {
    let (expected, mut scene) = run(dense_scene(SpawnOrder::Forward));
    let resting = (scene.states().iter())
        .filter(|(entity, _, _)| matches!(scene.rest(*entity), Some(RestState::Resting(_))))
        .count();
    assert!(resting > 100, "the items rest after the fall: {resting}");
    let (actual, _) = run(dense_scene(SpawnOrder::Reverse));
    assert!(
        actual == expected,
        "the reverse spawn order gives the same state"
    );
}

#[test]
fn cmp_015_a_write_adds_its_impulse_to_the_velocity_of_its_target_and_wakes_it() {
    let (_, mut scene) = run(dense_scene(SpawnOrder::Forward));
    let resting: Vec<_> = (scene.states().into_iter())
        .filter(|(entity, _, _)| matches!(scene.rest(*entity), Some(RestState::Resting(_))))
        .map(|(entity, _, state)| (entity, state))
        .collect();
    let [(target, before), (other, other_before), ..] = resting[..] else {
        panic!("two resting bodies: {}", resting.len());
    };
    for entity in [target, other] {
        scene.app.world_mut().entity_mut(entity).insert(MotionHold);
    }
    let effect = DVec3::new(0.25, 0.5, -0.125);
    scene.velocity_mut(target).expect("a body").0 += effect;
    scene.step();
    let after = scene.state(target).expect("the target stays");
    assert_eq!(
        after.velocity,
        before.velocity + effect,
        "the target adds the impulse"
    );
    assert_eq!(
        scene.rest(target),
        Some(RestState::Awake),
        "the write wakes the target"
    );
    assert_eq!(
        scene.state(other).expect("the other entity stays").velocity,
        other_before.velocity,
        "another body keeps its velocity"
    );
}
