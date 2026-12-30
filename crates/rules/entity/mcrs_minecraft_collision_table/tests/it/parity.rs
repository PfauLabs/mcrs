use glam::DVec3;
use mcrs_minecraft_collision_query::EntityCollider;
use mcrs_minecraft_collision_query::PushFlags;
use mcrs_minecraft_collision_query::PushRow;
use mcrs_minecraft_collision_query::PushRules;
use mcrs_minecraft_collision_query::PushTargets;
use mcrs_minecraft_collision_query::Scratch;
use mcrs_minecraft_collision_query::Tables;
use mcrs_minecraft_collision_query::TeamSlot;
use mcrs_minecraft_collision_query::View;
use mcrs_minecraft_collision_query::push_entity;
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_entity_key::EntityId;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_key::KeyedStream;
use mcrs_minecraft_entity_tick::Liveness;
use mcrs_minecraft_entity_tick::LivingMoving;
use mcrs_minecraft_entity_tick::MovePath;
use mcrs_minecraft_entity_tick::Moving;
use mcrs_minecraft_entity_tick::RestState;
use mcrs_minecraft_entity_tick::Side;
use mcrs_minecraft_entity_tick::tick_entity;
use mcrs_minecraft_motion_state::BodyState;
use mcrs_minecraft_motion_state::GaitState;
use mcrs_minecraft_motion_state::LavaCurrent;
use mcrs_minecraft_motion_state::MotionAttributes;
use mcrs_minecraft_motion_state::MotionEffects;
use mcrs_minecraft_motion_state::MotionRow;
use mcrs_minecraft_motion_state::OrientationState;
use mcrs_minecraft_motion_state::TravelState;
use mcrs_minecraft_physics_fixtures::ListedEntities;
use mcrs_minecraft_physics_fixtures::TestWorld;

use crate::common;
use crate::fixture;

use fixture::Failure;
use fixture::Fixture;
use fixture::Recorded;
use fixture::compare;
use fixture::start_state;

struct Simulated<'a> {
    recorded: &'a Recorded,
    row: MotionRow,
    body: BodyState,
    gait: GaitState,
    travel: TravelState,
    no_gravity: bool,
    age: u32,
    phase: u8,
    rest: RestState,
    path: MovePath,
    attributes: MotionAttributes,
    effects: MotionEffects,
    failure: Failure,
}

fn replay(
    fixture: &Fixture,
    tables: &Tables,
    colliders: &[EntityCollider],
    entities: &mut [Simulated<'_>],
) {
    let mut world = world_of(fixture);
    let mut scratch = Scratch::new();
    let mut actions = Vec::new();
    let rules = PushRules::default();
    let ticks = entities
        .iter()
        .map(|entity| entity.recorded.ticks.len())
        .max()
        .unwrap_or(0);
    for tick in 1..ticks {
        for (min, max, state) in fixture::changes_before(fixture, tick) {
            world.fill(min, max, state);
        }
        let rows: Vec<PushRow> = entities
            .iter()
            .enumerate()
            .filter_map(|(index, entity)| push_row(entity, index))
            .collect();
        let colliders = ListedEntities {
            colliders: colliders.to_vec(),
            rows,
        };
        let view = View::new(&world, &colliders, tables);
        for (index, entity) in entities.iter_mut().enumerate() {
            if entity.failure.is_some() {
                continue;
            }
            let Some(Some(expected)) = entity.recorded.ticks.get(tick).copied() else {
                continue;
            };
            let own = push_row(entity, index);
            actions.clear();
            let living = entity.row.category.is_living();
            let orientation = OrientationState::default();
            let moving = Moving {
                key: EntityUuid::from_u128(0),
                kind: &entity.row,
                body: &mut entity.body,
                age: entity.age,
                phase: entity.phase,
                last_path: &mut entity.path,
                rest: &mut entity.rest,
                no_gravity: entity.no_gravity,
                lava_current: LavaCurrent::Normal,
                game_time: 0,
                living: living.then_some(LivingMoving {
                    steering: None,
                    gait: &mut entity.gait,
                    orientation: &orientation,
                    attributes: entity.attributes,
                    effects: entity.effects,
                    travel: entity.travel,
                    walks_on_powder_snow: false,
                    liveness: Liveness::Alive,
                }),
            };
            tick_entity(view, SERVER, moving, true, &mut actions, &mut scratch);
            if let Some(own) = own {
                let stream = KeyedStream::new(&own.key, tick as u64);
                push_entity(
                    &colliders,
                    &own,
                    &rules,
                    &stream,
                    &mut entity.body.velocity,
                    &mut scratch,
                );
            }
            entity.age = entity.age.wrapping_add(1);
            entity.failure = compare(&entity.body, &expected).map(|text| (tick, text));
        }
    }
}

fn push_row(entity: &Simulated<'_>, index: usize) -> Option<PushRow> {
    entity.row.category.is_living().then(|| {
        let id = EntityId(index as u32 + 1);
        let width = entity.row.dimensions.width;
        PushRow {
            position: entity.body.position,
            previous: entity.body.position,
            half_width: width / 2.0,
            height: entity.row.dimensions.height,
            key: EntityUuid::from_u128(u128::from(index as u32)),
            host: u64::from(id.0),
            root_vehicle: id,
            team: TeamSlot::default(),
            flags: if entity.recorded.kind == "armor_stand" {
                PushFlags::empty()
            } else {
                PushFlags::PUSHABLE
            },
            push_targets: if entity.recorded.kind == "armor_stand" {
                PushTargets::None
            } else {
                PushTargets::Each
            },
        }
    })
}

fn world_of(fixture: &Fixture) -> TestWorld {
    let mut world = TestWorld::new();
    for (min, max, state) in fixture::block_boxes(fixture) {
        world.fill(min, max, state);
    }
    world.set_border(fixture::border_of(fixture));
    world
}

const SERVER: Side = Side::Server { authority: true };

#[test]
fn server_entities_follow_the_vanilla_fixtures() {
    let tables = Tables::new(common::table().clone());
    let mut failures = String::new();
    let mut checked = 0;
    for fixture in fixture::fixtures(&mcrs_minecraft_fixtures::fixture("physics").files()) {
        let colliders: Vec<EntityCollider> = fixture
            .entities
            .iter()
            .filter(|recorded| recorded.collider)
            .filter_map(|recorded| {
                let sample = recorded.ticks.first().copied().flatten()?;
                Some(EntityCollider {
                    bounds: Aabb::of_entity(DVec3::from_array(sample.pos), 1.0, 1.0),
                    id: EntityId(1000),
                })
            })
            .collect();
        let runs: Vec<Vec<Failure>> = (0..4)
            .map(|phase| {
                let mut entities: Vec<Simulated<'_>> = fixture::simulated(&fixture)
                    .filter_map(|(recorded, row)| {
                        let first = recorded.ticks.first().copied().flatten()?;
                        let start = start_state(recorded, &row, &first);
                        Some(Simulated {
                            recorded,
                            row,
                            body: start.body,
                            gait: GaitState::default(),
                            travel: start.travel,
                            no_gravity: start.no_gravity,
                            age: 0,
                            phase,
                            rest: RestState::Awake,
                            path: MovePath::at(start.body.position),
                            attributes: start
                                .instances
                                .as_ref()
                                .map_or_else(MotionAttributes::default, MotionAttributes::of),
                            effects: start.effects,
                            failure: None,
                        })
                    })
                    .collect();
                replay(&fixture, &tables, &colliders, &mut entities);
                entities.into_iter().map(|entity| entity.failure).collect()
            })
            .collect();
        checked += fixture::report(&fixture, &runs, &mut failures);
    }
    println!("{checked} recorded entities");
    assert!(failures.is_empty(), "{}", failures);
}
