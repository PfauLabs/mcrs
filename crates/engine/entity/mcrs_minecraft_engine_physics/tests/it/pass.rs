use std::collections::BTreeMap;

use bevy_ecs::entity::Entity;
use bevy_ecs::query::Has;
use bevy_ecs::query::With;
use glam::DVec3;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_body_grid::BodyGrid;
use mcrs_minecraft_body_grid::TileBodies;
use mcrs_minecraft_body_grid::grid_row;
use mcrs_minecraft_collision_query::GridFlags;
use mcrs_minecraft_collision_query::GridRow;
use mcrs_minecraft_engine_damage::Dying;
use mcrs_minecraft_engine_entity_motion::Body;
use mcrs_minecraft_engine_entity_motion::BodyStart;
use mcrs_minecraft_engine_entity_motion::Gait;
use mcrs_minecraft_engine_entity_motion::LifelessStart;
use mcrs_minecraft_engine_entity_motion::LivingStart;
use mcrs_minecraft_engine_entity_motion::NoGravity;
use mcrs_minecraft_engine_entity_motion::Orientation;
use mcrs_minecraft_engine_entity_motion::Travel;
use mcrs_minecraft_engine_entity_motion_state::BodyRequest;
use mcrs_minecraft_engine_entity_motion_state::BodyWrite;
use mcrs_minecraft_engine_entity_motion_state::MotionHold;
use mcrs_minecraft_engine_entity_motion_state::MotionId;
use mcrs_minecraft_engine_entity_motion_state::StepOutcome;
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_engine_physics_fixtures::TestScene;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_key::TileKey;
use mcrs_minecraft_entity_tick::RestState;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_motion_state::MotionRow;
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
            &Body,
            Option<&Orientation>,
            &NoGravity,
            &Travel,
            Option<&Gait>,
            &EntityType,
            &MotionId,
            Option<&Steering>,
        )>();
        let mut bodies: Vec<_> = query
            .iter(world)
            .map(
                |(entity, key, body, orientation, no_gravity, travel, gait, kind, id, steering)| {
                    let start: BodyStart = match (orientation, gait) {
                        (Some(orientation), Some(gait)) => LivingStart {
                            body: *body.state(),
                            orientation: *orientation.state(),
                            travel: travel.state(),
                            gait: *gait.state(),
                            no_gravity: no_gravity.get(),
                        }
                        .into(),
                        _ => LifelessStart {
                            body: *body.state(),
                            travel: travel.state(),
                            no_gravity: no_gravity.get(),
                        }
                        .into(),
                    };
                    (entity, *key, start, *kind, id.0, steering.copied())
                },
            )
            .collect();
        bodies.sort_by_key(|(_, key, _, _, _, _)| std::cmp::Reverse(*key));
        for &(entity, ..) in &bodies {
            scene.app.world_mut().despawn(entity);
        }
        for (_, key, start, kind, id, steering) in bodies {
            let entity = scene
                .spawn(id, key, start, kind)
                .expect("the start was read from the body of the same type");
            if let Some(steering) = steering {
                scene.app.world_mut().entity_mut(entity).insert(steering);
            }
        }
    }
    scene
}

fn push_impulses(scene: &mut TestScene) {
    let mut tiles: BTreeMap<TileKey, Vec<Entity>> = BTreeMap::new();
    for (entity, _, body) in scene.bodies() {
        let targets = tiles.entry(TileKey::at(body.position)).or_default();
        if targets.len() < 3 {
            targets.push(entity);
        }
    }
    let requests = tiles.values().flatten().flat_map(|&target| {
        [1.0, 2.0].map(|step| {
            let effect = DVec3::new(0.1 / 3.0, 0.0, 0.07 * step);
            BodyRequest::new(target, BodyWrite::Impulse(effect))
        })
    });
    scene.app.world_mut().write_message_batch(requests);
}

fn run(mut scene: TestScene) -> (String, TestScene) {
    for tick in 0..TICKS {
        if tick % 10 == 3 {
            push_impulses(&mut scene);
        }
        scene.step();
    }
    let states: Vec<_> = (scene.bodies().into_iter())
        .map(|(entity, key, body)| (key, body, scene.orientation(entity), scene.rest(entity)))
        .collect();
    let grid = scene.app.world().resource::<BodyGrid>();
    let mut tiles: Vec<TileKey> = (states.iter())
        .map(|(_, body, _, _)| TileKey::at(body.position))
        .collect();
    tiles.sort_unstable();
    tiles.dedup();
    let rows: Vec<&[GridRow]> = tiles.iter().map(|&tile| grid.tile(tile).rows()).collect();
    (format!("{states:?}\n{rows:?}"), scene)
}

#[test]
fn inv_015_the_pass_gives_the_same_state_for_each_spawn_order() {
    let (expected, mut scene) = run(dense_scene(SpawnOrder::Forward));
    let resting = (scene.bodies().iter())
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
fn the_grid_that_the_pass_keeps_equals_a_rebuild() {
    for start in [
        dense_scene(SpawnOrder::Forward),
        TestScene::new(2, 12, 0, 3),
    ] {
        let (_, mut scene) = run(start);
        let world = scene.app.world_mut();
        let mut query = world.query_filtered::<(
            &EntityUuid,
            &Body,
            &StepOutcome,
            &MotionId,
            &Attributes,
            Has<Dying>,
        ), With<Gait>>();
        let rows: Vec<GridRow> = query
            .iter(world)
            .map(|(key, body, outcome, id, attributes, dying)| {
                let flags = if dying {
                    GridFlags::empty()
                } else {
                    GridFlags::PUSHABLE
                };
                let scale = attributes
                    .instances()
                    .value(Attribute::Scale)
                    .unwrap_or(Attribute::Scale.definition().default);
                grid_row(
                    *key,
                    body.state(),
                    outcome.path,
                    &MotionRow::zombie(),
                    scale,
                    id.0,
                    flags,
                )
            })
            .collect();
        scene.step();

        let mut tiles: BTreeMap<TileKey, Vec<GridRow>> = BTreeMap::new();
        for row in rows {
            tiles
                .entry(TileKey::at(row.position))
                .or_default()
                .push(row);
        }
        let grid = scene.app.world().resource::<BodyGrid>();
        for (&tile, inside) in &tiles {
            let mut expected = TileBodies::default();
            expected.fill(tile, inside);
            assert_eq!(grid.tile(tile).rows(), expected.rows(), "tile {tile:?}");
        }
        for &tile in tiles.keys() {
            for (dx, dz) in [
                (-1, -1),
                (-1, 0),
                (-1, 1),
                (0, -1),
                (0, 1),
                (1, -1),
                (1, 0),
                (1, 1),
            ] {
                let neighbour = TileKey::new(tile.x + dx, tile.y, tile.z + dz);
                if !tiles.contains_key(&neighbour) {
                    assert!(
                        grid.tile(neighbour).rows().is_empty(),
                        "tile {neighbour:?} holds no body, so a body that left it left no row"
                    );
                }
            }
        }
        assert!(
            tiles.len() > 4,
            "the bodies spread over several tiles, so the grid moved rows between tiles"
        );
    }
}

#[test]
fn cmp_015_a_write_adds_its_impulse_to_the_velocity_of_its_target_and_wakes_it() {
    let (_, mut scene) = run(dense_scene(SpawnOrder::Forward));
    let resting: Vec<_> = (scene.bodies().into_iter())
        .filter(|(entity, _, _)| matches!(scene.rest(*entity), Some(RestState::Resting(_))))
        .map(|(entity, _, body)| (entity, body))
        .collect();
    let [(target, before), (other, other_before), ..] = resting[..] else {
        panic!("two resting bodies: {}", resting.len());
    };
    for entity in [target, other] {
        scene.app.world_mut().entity_mut(entity).insert(MotionHold);
    }
    let effect = DVec3::new(0.25, 0.5, -0.125);
    scene
        .app
        .world_mut()
        .write_message(BodyRequest::new(target, BodyWrite::Impulse(effect)));
    scene.step();
    let after = scene.body(target).expect("the target stays");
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
        scene.body(other).expect("the other body stays").velocity,
        other_before.velocity,
        "another body keeps its velocity"
    );
}
