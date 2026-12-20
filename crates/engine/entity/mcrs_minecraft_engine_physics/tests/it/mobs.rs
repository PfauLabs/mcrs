use bevy_app::FixedUpdate;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::Messages;
use bevy_ecs::query::With;
use bevy_ecs::resource::Resource;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::system::Res;
use bevy_ecs::system::ResMut;
use glam::DVec3;
use mcrs_minecraft_damage::DamageSource;
use mcrs_minecraft_damage::Hit;
use mcrs_minecraft_damage::HitOutcome;
use mcrs_minecraft_damage::max_health;
use mcrs_minecraft_engine_damage::Damaged;
use mcrs_minecraft_engine_damage::HitTarget;
use mcrs_minecraft_engine_damage::PendingHits;
use mcrs_minecraft_engine_dimension::{CellEntityIds, EntityIdRange};
use mcrs_minecraft_engine_entity_motion::Body;
use mcrs_minecraft_engine_entity_motion_state::MotionHold;
use mcrs_minecraft_engine_entity_motion_state::MotionId;
use mcrs_minecraft_engine_entity_motion_state::Movers;
use mcrs_minecraft_engine_mob::Mob;
use mcrs_minecraft_engine_mob::MobChanges;
use mcrs_minecraft_engine_mob::MobExtras;
use mcrs_minecraft_engine_mob::MobIndex;
use mcrs_minecraft_engine_mob::MobPublish;
use mcrs_minecraft_engine_mob::MobSpawnRequest;
use mcrs_minecraft_engine_mob::SpawnSetup;
use mcrs_minecraft_engine_mob::Spawned;
use mcrs_minecraft_engine_mob_ai::AiBody;
use mcrs_minecraft_engine_physics::mob_body;
use mcrs_minecraft_engine_physics_fixtures::FLOOR;
use mcrs_minecraft_engine_physics_fixtures::TestScene;
use mcrs_minecraft_engine_tick::PaceEdit;
use mcrs_minecraft_engine_tick::TickPace;
use mcrs_minecraft_entity::EntityTypeData;
use mcrs_minecraft_entity::attribute_bases;
use mcrs_minecraft_entity_attribute::AttributeInstances;
use mcrs_minecraft_entity_key::{EntityId, EntityUuid, WriterKey};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_motion_state::MotionAttributes;
use mcrs_minecraft_motion_state::MoveInput;
use mcrs_minecraft_motion_state::Steering;
use mcrs_minecraft_motion_state::WantedRotation;

fn pig_health() -> f32 {
    EntityTypeData::PIG
        .attribute_bases()
        .map_or(0.0, |bases| max_health(&AttributeInstances::new(bases)))
}

fn pig(scene: &mut TestScene, id: u64, position: DVec3) -> Entity {
    let key = EntityUuid::from_u128(u128::from(id));
    let health = pig_health();
    scene.spawn_with_health(
        EntityId(id),
        key,
        mob_body(position),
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

#[derive(Clone, Copy, Debug)]
enum DecayCase {
    NoAi,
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
            DecayCase::NoAi,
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
            .query_filtered::<Entity, With<AiBody>>()
            .single(world)
            .expect("the scene has one mob with an AI");
        world.entity_mut(mob).insert(Steering {
            input: start,
            ..Steering::default()
        });
        match case {
            DecayCase::NoAi => {
                let mut entity = world.entity_mut(mob);
                entity.remove::<AiBody>();
                if let Some(mut mob) = entity.get_mut::<Mob>() {
                    mob.looks.no_ai = true;
                }
            }
            DecayCase::Frozen => {
                let mut pace = TickPace::new(20);
                pace.edit(PaceEdit::Freeze);
                pace.begin_tick();
                world.insert_resource(pace);
            }
            DecayCase::Held => {
                world.entity_mut(mob).insert(MotionHold);
            }
            DecayCase::StillAi => {}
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
fn spawn_gives_each_mob_the_step_height_and_jump_strength_of_its_type() {
    const JUMP: f64 = 0.42_f32 as f64;
    let cases = [
        (EntityType::Pig, 0.6, JUMP),
        (EntityType::ArmorStand, 0.0, JUMP),
        (EntityType::Turtle, 1.0, JUMP),
        (EntityType::Frog, 1.0, JUMP),
        (EntityType::Axolotl, 1.0, JUMP),
        (EntityType::IronGolem, 1.0, JUMP),
        (EntityType::CopperGolem, 1.0, JUMP),
        (EntityType::Enderman, 1.0, JUMP),
        (EntityType::Ravager, 1.0, JUMP),
        (EntityType::Drowned, 1.0, JUMP),
        (EntityType::Horse, 1.0, 0.7),
        (EntityType::Donkey, 1.0, 0.5),
        (EntityType::Mule, 1.0, 0.5),
        (EntityType::Llama, 1.0, 0.5),
        (EntityType::TraderLlama, 1.0, 0.5),
        (EntityType::SkeletonHorse, 1.0, 0.7),
        (EntityType::ZombieHorse, 1.0, 0.7),
        (EntityType::Creaking, 1.0625, JUMP),
        (EntityType::Camel, 1.5, JUMP),
        (EntityType::CamelHusk, 1.5, JUMP),
    ];
    for (entity_type, step_height, jump_strength) in cases {
        let bases = attribute_bases(entity_type).expect("a mob has attribute bases");
        let attributes = MotionAttributes::of(&AttributeInstances::new(bases));
        assert_eq!(
            (attributes.step_height, attributes.jump_strength),
            (step_height, jump_strength),
            "{entity_type:?} spawns with the bases of its type"
        );
    }
}

#[test]
fn psh_two_pigs_in_one_point_push_each_other_apart_on_the_floor() {
    let mut scene = TestScene::new(1, 0, 0, 1);
    let start = DVec3::new(5.5, f64::from(FLOOR) + 2.0, 5.5);
    let first = pig(&mut scene, 2, start);
    let second = pig(&mut scene, 4, start + DVec3::new(0.01, 0.0, 0.0));

    for _ in 0..60 {
        scene.step();
    }

    let [first, second] = [first, second].map(|entity| position(&scene, entity));
    assert!(
        (first.x - second.x).abs() > 0.5,
        "the push separates the boxes: {first} and {second}"
    );
    assert_eq!(
        [first.y, second.y],
        [f64::from(FLOOR); 2],
        "both fall onto the floor"
    );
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

#[derive(Resource, Default)]
struct Published {
    spawned: Vec<Spawned>,
}

fn publish(changes: Res<MobChanges>, mut published: ResMut<Published>) {
    published.spawned.extend_from_slice(changes.spawned());
}

#[test]
fn a_spawn_request_makes_one_mob_per_uuid_and_a_death_despawns_it() {
    let mut scene = TestScene::new(1, 0, 0, 1);
    scene.app.init_resource::<Published>();
    scene
        .app
        .add_systems(FixedUpdate, publish.in_set(MobPublish));
    let ids = EntityIdRange::starting_at(100).expect("the range fits");
    scene
        .app
        .world_mut()
        .resource_mut::<CellEntityIds>()
        .add(ids);
    let request = |uuid: u128, x: f64| MobSpawnRequest {
        kind: &EntityTypeData::PIG,
        position: DVec3::new(x, f64::from(FLOOR), 5.5),
        uuid,
        setup: SpawnSetup::None,
        extras: MobExtras::default(),
    };
    for (uuid, x) in [(9, 5.5), (3, 9.5), (9, 12.5)] {
        scene.app.world_mut().write_message(request(uuid, x));
    }
    scene.step();

    let index = scene.app.world().resource::<MobIndex>();
    let [first, second] = [3, 9].map(|uuid| {
        index
            .get(EntityUuid::from_u128(uuid))
            .expect("the mob is indexed by its UUID")
    });
    let world = scene.app.world();
    let ids = [first, second].map(|entity| world.get::<MotionId>(entity).map(|id| id.0));
    assert_eq!(
        ids,
        [Some(EntityId(100)), Some(EntityId(102))],
        "ids in UUID order"
    );
    let uuids =
        [first, second].map(|entity| world.get::<EntityUuid>(entity).map(EntityUuid::as_u128));
    assert_eq!(uuids, [Some(3), Some(9)]);
    let spawned: Vec<Entity> = (world.resource::<Published>().spawned.iter())
        .map(|spawned| spawned.entity)
        .collect();
    assert_eq!(spawned, [first, second]);
    assert_eq!(
        scene.bodies().len(),
        2,
        "the second request for UUID 9 is refused"
    );

    let tick = scene.tick;
    let world = scene.app.world_mut();
    let key = *world.get::<EntityUuid>(first).expect("a key");
    let body = *world.get::<Body>(first).expect("a body").state();
    let target = HitTarget {
        entity: first,
        key,
        position: body.position,
    };
    world.resource_mut::<PendingHits>().push(
        target,
        WriterKey::Command { sequence: 0 },
        tick,
        Hit::new(100.0, DamageSource::of(0)),
        None,
    );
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
        world.resource::<MobIndex>().get(EntityUuid::from_u128(3)),
        None,
        "its UUID is free"
    );

    scene.app.world_mut().despawn(second);
    assert_eq!(
        scene
            .app
            .world()
            .resource::<MobIndex>()
            .get(EntityUuid::from_u128(9)),
        None,
        "a mob despawned from outside the pass frees its UUID too"
    );
}

#[test]
fn a_request_that_waits_for_an_id_keeps_its_uuid_from_a_later_request() {
    let mut scene = TestScene::new(1, 0, 0, 1);
    let request = |uuid: u128, x: f64| MobSpawnRequest {
        kind: &EntityTypeData::PIG,
        position: DVec3::new(x, f64::from(FLOOR), 5.5),
        uuid,
        setup: SpawnSetup::None,
        extras: MobExtras::default(),
    };
    for (uuid, x) in [(5, 5.5), (6, 7.5)] {
        scene.app.world_mut().write_message(request(uuid, x));
    }
    scene.step();
    for (uuid, x) in [(5, 9.5), (7, 12.5)] {
        scene.app.world_mut().write_message(request(uuid, x));
    }
    scene.step();
    let ids = EntityIdRange::starting_at(100).expect("the range fits");
    scene
        .app
        .world_mut()
        .resource_mut::<CellEntityIds>()
        .add(ids);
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
fn a_spawn_request_whose_type_has_no_type_data_makes_no_mob_and_takes_no_id() {
    static NO_ROW: EntityTypeData = {
        let mut row = EntityTypeData::PIG;
        row.entity_type = EntityType::Zombie;
        row
    };
    let mut scene = TestScene::new(1, 0, 0, 1);
    let ids = EntityIdRange::starting_at(100).expect("the range fits");
    scene
        .app
        .world_mut()
        .resource_mut::<CellEntityIds>()
        .add(ids);
    for (kind, uuid) in [(&NO_ROW, 4), (&EntityTypeData::PIG, 5)] {
        scene.app.world_mut().write_message(MobSpawnRequest {
            kind,
            position: DVec3::new(5.5, f64::from(FLOOR), 5.5),
            uuid,
            setup: SpawnSetup::None,
            extras: MobExtras::default(),
        });
    }
    scene.step();

    let world = scene.app.world_mut();
    let mut mobs = world.query_filtered::<(&EntityUuid, &EntityType, &MotionId), With<Mob>>();
    let spawned: Vec<(u128, EntityType, EntityId)> = mobs
        .iter(world)
        .map(|(key, &entity_type, id)| (key.as_u128(), entity_type, id.0))
        .collect();
    assert_eq!(spawned, [(5, EntityType::Pig, EntityId(100))]);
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
    let ids = EntityIdRange::starting_at(100).expect("the range fits");
    scene
        .app
        .world_mut()
        .resource_mut::<CellEntityIds>()
        .add(ids);
    let starts: Vec<DVec3> = (0..rows.len())
        .map(|index| DVec3::new(4.5 + 3.0 * index as f64, f64::from(FLOOR), 5.5))
        .collect();
    for ((uuid, row), start) in (1..).zip(&rows).zip(&starts) {
        scene.app.world_mut().write_message(MobSpawnRequest {
            kind: &EntityTypeData::PIG,
            position: *start + DVec3::Y * row.height,
            uuid,
            setup: SpawnSetup::None,
            extras: MobExtras {
                no_ai: true,
                on_ground: row.on_ground,
                ..MobExtras::default()
            },
        });
    }
    for _ in 0..21 {
        scene.step();
    }
    let index = scene.app.world().resource::<MobIndex>();
    let entities: Vec<Entity> = (1..=rows.len() as u128)
        .map(|uuid| {
            index
                .get(EntityUuid::from_u128(uuid))
                .expect("the mob is indexed by its UUID")
        })
        .collect();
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
