use bevy_ecs::entity::Entity;
use bevy_ecs::message::Messages;
use bevy_ecs::query::With;
use glam::DVec3;
use mcrs_minecraft_damage::DamageSource;
use mcrs_minecraft_damage::Hit;
use mcrs_minecraft_damage::HitOutcome;
use mcrs_minecraft_engine_damage::Damaged;
use mcrs_minecraft_engine_damage::type_max_health;
use mcrs_minecraft_engine_dimension::EntityIndex;
use mcrs_minecraft_engine_entity_motion::Body;
use mcrs_minecraft_engine_entity_motion::BodyStart;
use mcrs_minecraft_engine_entity_motion::{mob_body, spawn_server_body};
use mcrs_minecraft_engine_entity_motion_state::MotionHold;
use mcrs_minecraft_engine_entity_motion_state::MotionId;
use mcrs_minecraft_engine_entity_motion_state::Movers;
use mcrs_minecraft_engine_mob::Mob;
use mcrs_minecraft_engine_mob_ai::MobAiState;
use mcrs_minecraft_engine_physics::first_setup;
use mcrs_minecraft_engine_physics_fixtures::FLOOR;
use mcrs_minecraft_engine_physics_fixtures::StillAi;
use mcrs_minecraft_engine_physics_fixtures::TestScene;
use mcrs_minecraft_engine_tick::PaceEdit;
use mcrs_minecraft_engine_tick::TickPace;
use mcrs_minecraft_entity_key::{EntityId, EntityUuid, KeyedStream};
use mcrs_minecraft_entity_kind::kind::Pig;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_mob_control::Navigation;
use mcrs_minecraft_motion_state::MoveInput;
use mcrs_minecraft_motion_state::Steering;
use mcrs_minecraft_motion_state::TravelState;
use mcrs_minecraft_motion_state::WantedRotation;
use mcrs_minecraft_protocol_field::entity::MobLooks;

fn pig(scene: &mut TestScene, id: u32, position: DVec3) -> Entity {
    let key = EntityUuid::from_u128(u128::from(id));
    let health = type_max_health(EntityType::Pig);
    scene.spawn_with_health(
        EntityId(id),
        key,
        BodyStart::at(position),
        EntityType::Pig,
        health,
    )
}

fn position(scene: &TestScene, entity: Entity) -> DVec3 {
    scene.body(entity).expect("the pig stays").position
}

fn turn(scene: &mut TestScene, entity: Entity, turn: impl FnOnce(&mut WantedRotation)) {
    let mut wanted = WantedRotation::from(scene.orientation(entity).expect("a mob"));
    turn(&mut wanted);
    let world = scene.app.world_mut();
    let steering = world.get::<Steering>(entity).copied().unwrap_or_default();
    world
        .entity_mut(entity)
        .insert(Steering { wanted, ..steering });
}

fn steer(scene: &mut TestScene, entity: Entity, steering: Steering) {
    scene.app.world_mut().entity_mut(entity).insert(steering);
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum DecayCase {
    NoNavigation,
    Frozen,
    Held,
    StillAi,
}

#[test]
fn the_input_of_a_mob_decays_in_each_tick_in_which_the_mob_ticks() {
    const DECAY: f32 = 0.98;
    let full = MoveInput {
        sideways: 0.5,
        vertical: 0.25,
        forward: 0.75,
    };
    let cases = [
        (
            DecayCase::NoNavigation,
            full,
            MoveInput {
                sideways: 0.5 * DECAY,
                vertical: 0.25,
                forward: 0.75 * DECAY,
            },
        ),
        (DecayCase::Frozen, full, full),
        (DecayCase::Held, full, full),
        (
            DecayCase::StillAi,
            MoveInput {
                sideways: 0.5,
                ..MoveInput::default()
            },
            MoveInput {
                sideways: 0.5 * DECAY,
                ..MoveInput::default()
            },
        ),
    ];
    for (case, start, decayed) in cases {
        let mut scene = TestScene::at_rest_with_input(1, 1, 3);
        let world = scene.app.world_mut();
        let mob = world
            .query_filtered::<Entity, With<MobAiState<StillAi>>>()
            .single(world)
            .expect("the scene has one mob with an AI");
        if case == DecayCase::NoNavigation {
            world.entity_mut(mob).remove::<Navigation>();
        }
        world.entity_mut(mob).insert(Steering {
            input: start,
            ..Steering::default()
        });
        match case {
            DecayCase::Frozen => {
                let mut pace = TickPace::new(20);
                pace.edit(PaceEdit::Freeze);
                pace.begin_tick();
                world.insert_resource(pace.state());
            }
            DecayCase::Held => {
                world.entity_mut(mob).insert(MotionHold);
            }
            DecayCase::NoNavigation | DecayCase::StillAi => {}
        }
        scene.step();
        let steering = scene
            .app
            .world()
            .get::<Steering>(mob)
            .copied()
            .expect("the mob keeps its input");
        assert_eq!(steering.input, decayed, "{case:?}");
    }
}

fn walker(scene: &mut TestScene, key: u128) -> Entity {
    (scene.bodies().into_iter())
        .filter(|(_, uuid, _)| *uuid == EntityUuid::from_u128(key))
        .map(|(entity, _, _)| entity)
        .next()
        .expect("the walker is in the scene")
}

#[test]
fn steering_moves_a_pig_in_its_step() {
    let mut scene = TestScene::new(1, 0, 0, 1);
    let start = DVec3::new(5.5, f64::from(FLOOR), 5.5);
    let pig = pig(&mut scene, 2, start);
    let forward = Steering {
        input: MoveInput {
            forward: 1.0,
            ..MoveInput::default()
        },
        jump: false,
        speed: 0.25,
        ..Steering::default()
    };

    for _ in 0..20 {
        steer(&mut scene, pig, forward);
        scene.step();
    }

    let end = position(&scene, pig);
    assert!(
        end.z - start.z > 1.0 && (end.x - start.x).abs() < 1e-9,
        "the yaw 0 walks to +z: {start} to {end}"
    );
}

#[test]
fn steering_wakes_a_resting_walker() {
    let mut scene = TestScene::new(1, 2, 0, 7);
    let standing = walker(&mut scene, 1);
    for _ in 0..60 {
        scene.step();
    }
    let start = position(&scene, standing);
    let steering = Steering {
        input: MoveInput {
            forward: 1.0,
            ..MoveInput::default()
        },
        jump: false,
        speed: 0.1,
        ..Steering::default()
    };
    steer(&mut scene, standing, steering);
    for _ in 0..5 {
        scene.step();
    }
    let end = position(&scene, standing);
    assert!(
        start.distance(end) > 0.1,
        "the walker walks from {start} to {end}"
    );
}

#[test]
fn a_wanted_rotation_that_only_turns_the_head_publishes_a_move() {
    let mut scene = TestScene::new(1, 2, 0, 7);
    let standing = walker(&mut scene, 1);
    let moved = |scene: &TestScene| {
        let movers = scene.app.world().resource::<Movers>();
        movers.entities().contains(&standing)
    };
    for _ in 0..60 {
        scene.step();
    }
    assert!(!moved(&scene), "the standing walker settled on the floor");
    turn(&mut scene, standing, |wanted| wanted.head_yaw = 45.0);
    scene.step();
    assert!(moved(&scene), "the turn of the head reaches the viewers");
}

fn spawn_pig(scene: &mut TestScene, uuid: u128, x: f64) -> Entity {
    let start = BodyStart::at(DVec3::new(x, f64::from(FLOOR), 5.5));
    scene.spawn_mob(EntityType::Pig, uuid, start, Mob::default())
}

#[test]
fn a_spawn_makes_one_mob_per_uuid_and_a_death_despawns_it() {
    let mut scene = TestScene::new(1, 0, 0, 1);
    let [second, first, repeated] =
        [(9, 5.5), (3, 9.5), (9, 12.5)].map(|(uuid, x)| spawn_pig(&mut scene, uuid, x));
    scene.step();

    let index = scene.app.world().resource::<EntityIndex>();
    assert_eq!(
        [3, 9].map(|uuid| index.get(EntityUuid::from_u128(uuid))),
        [Some(first), Some(second)],
        "the index holds the first mob of each UUID"
    );
    let world = scene.app.world();
    let ids = [first, second].map(|entity| world.get::<MotionId>(entity).map(|id| id.0));
    assert_eq!(
        ids,
        [Some(EntityId(2)), Some(EntityId(4))],
        "ids in UUID order"
    );
    let uuids =
        [first, second].map(|entity| world.get::<EntityUuid>(entity).map(EntityUuid::as_u128));
    assert_eq!(uuids, [Some(3), Some(9)]);
    assert!(world.get_entity(repeated).is_err());
    assert_eq!(
        scene.bodies().len(),
        2,
        "the second mob with UUID 9 is refused"
    );

    scene
        .hit(first, Hit::new(100.0, DamageSource::of(0)))
        .expect("the mob has a key and a body");
    scene.step();
    let outcome = (scene.app.world().resource::<Messages<Damaged>>())
        .iter_current_update_messages()
        .find(|damaged| damaged.target == first)
        .map(|damaged| damaged.report.outcome);
    assert!(
        outcome.is_some_and(|outcome| outcome != HitOutcome::Rejected),
        "the mob is living"
    );
    for _ in 0..25 {
        scene.step();
    }
    let world = scene.app.world();
    assert!(
        world.get_entity(first).is_err(),
        "the dead mob is despawned"
    );
    assert_eq!(
        world
            .resource::<EntityIndex>()
            .get(EntityUuid::from_u128(3)),
        None,
        "its UUID is free"
    );

    scene.app.world_mut().despawn(second);
    assert_eq!(
        scene
            .app
            .world()
            .resource::<EntityIndex>()
            .get(EntityUuid::from_u128(9)),
        None,
        "a mob despawned from outside the pass frees its UUID too"
    );
}

#[test]
fn an_entity_with_a_taken_uuid_or_without_a_part_takes_no_id() {
    let mut scene = TestScene::new(1, 0, 0, 1);
    let start = BodyStart::at(DVec3::new(5.5, f64::from(FLOOR), 5.5));
    let world = scene.app.world_mut();
    let item = world.spawn_empty().id();
    let key = EntityUuid::from_u128(1);
    spawn_server_body(world.commands().entity(item), key, EntityType::Item, start);
    world.flush();
    let refused = [
        spawn_pig(&mut scene, 1, 9.5),
        scene.app.world_mut().spawn((Pig, Mob::default())).id(),
        (scene.app.world_mut())
            .spawn((Mob::default(), mob_body(EntityUuid::from_u128(2), start)))
            .id(),
    ];
    let accepted = spawn_pig(&mut scene, 9, 12.5);
    scene.step();

    let world = scene.app.world();
    for entity in refused {
        assert!(world.get_entity(entity).is_err(), "{entity}");
    }
    assert_eq!(world.resource::<EntityIndex>().get(key), Some(item));
    assert_eq!(
        world.get::<MotionId>(accepted).map(|id| id.0),
        Some(EntityId(2)),
        "the refused entities take no id"
    );
}

#[test]
fn a_later_spawn_with_the_uuid_of_a_mob_makes_no_second_mob() {
    let mut scene = TestScene::new(1, 0, 0, 1);
    for (uuid, x) in [(5, 5.5), (6, 7.5)] {
        spawn_pig(&mut scene, uuid, x);
    }
    scene.step();
    for (uuid, x) in [(5, 9.5), (7, 12.5)] {
        spawn_pig(&mut scene, uuid, x);
    }
    scene.step();

    let world = scene.app.world_mut();
    let mut mobs = world.query_filtered::<(&EntityUuid, &Body), With<Mob>>();
    let mut spawned: Vec<(u128, f64)> = mobs
        .iter(world)
        .map(|(key, body)| (key.as_u128(), body.state().position.x))
        .collect();
    spawned.sort_by_key(|(uuid, _)| *uuid);
    assert_eq!(spawned, [(5, 5.5), (6, 7.5), (7, 12.5)]);
}

#[test]
fn trk_sum_008_the_first_setup_gives_the_left_hand_to_each_mob_but_the_cave_spider() {
    const MOBS: u128 = 100;
    let kinds = [
        (EntityType::Zombie, true),
        (EntityType::Husk, true),
        (EntityType::Drowned, true),
        (EntityType::Skeleton, true),
        (EntityType::Stray, true),
        (EntityType::Spider, true),
        (EntityType::CaveSpider, false),
        (EntityType::Creeper, true),
        (EntityType::IronGolem, true),
        (EntityType::Mooshroom, true),
        (EntityType::PolarBear, true),
        (EntityType::Villager, true),
        (EntityType::Cat, true),
        (EntityType::Wolf, true),
        (EntityType::Frog, true),
    ];
    for (entity_type, takes_the_left_hand) in kinds {
        let looks: Vec<MobLooks> = (0..MOBS)
            .map(|uuid| {
                let stream = KeyedStream::new(&EntityUuid::from_u128(uuid), 0);
                first_setup(entity_type, &stream, None).looks
            })
            .collect();
        let left = MobLooks {
            left_handed: true,
            ..MobLooks::default()
        };
        assert_eq!(
            looks.contains(&left),
            takes_the_left_hand,
            "{entity_type:?}"
        );
        assert!(
            looks
                .iter()
                .all(|looks| *looks == left || *looks == MobLooks::default()),
            "{entity_type:?} has the default form"
        );
    }
}

#[test]
fn ord_016_017_a_mob_with_no_ai_keeps_its_position_and_its_birth_flag() {
    struct Row {
        name: &'static str,
        height: f64,
        on_ground: bool,
    }
    let rows = [
        Row {
            name: "on the floor without OnGround",
            height: 0.0,
            on_ground: false,
        },
        Row {
            name: "on the floor with OnGround",
            height: 0.0,
            on_ground: true,
        },
        Row {
            name: "two blocks above the floor",
            height: 2.0,
            on_ground: false,
        },
    ];
    let mut scene = TestScene::new(1, 0, 0, 1);
    let starts: Vec<DVec3> = (0..rows.len())
        .map(|index| DVec3::new(4.5 + 3.0 * index as f64, f64::from(FLOOR), 5.5))
        .collect();
    let mut entities = Vec::new();
    for ((uuid, row), start) in (1..).zip(&rows).zip(&starts) {
        let mut body = BodyStart::at(*start + DVec3::Y * row.height);
        body.body.flags.on_ground = row.on_ground;
        body.travel = TravelState::Closed;
        let mob = Mob {
            looks: MobLooks {
                no_ai: true,
                ..MobLooks::default()
            },
            ..Mob::default()
        };
        entities.push(scene.spawn_mob(EntityType::Pig, uuid, body, mob));
    }
    for _ in 0..21 {
        scene.step();
    }
    for ((row, start), entity) in rows.iter().zip(&starts).zip(entities) {
        let body = scene.body(entity).expect("the pig stays");
        assert_eq!(
            body.position,
            *start + DVec3::Y * row.height,
            "{}: the pig does no travel step",
            row.name
        );
        assert_eq!(
            body.flags.on_ground, row.on_ground,
            "{}: the flag of the birth stays",
            row.name
        );
    }
}
