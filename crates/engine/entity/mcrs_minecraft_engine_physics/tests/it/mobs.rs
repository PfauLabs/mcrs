use bevy_ecs::bundle::Bundle;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::Messages;
use bevy_ecs::query::With;
use glam::DVec3;
use mcrs_minecraft_damage::DamageSource;
use mcrs_minecraft_damage::Hit;
use mcrs_minecraft_damage::HitOutcome;
use mcrs_minecraft_engine_damage::Damaged;
use mcrs_minecraft_engine_entity::EntityIndex;
use mcrs_minecraft_engine_entity_data::NoAi;
use mcrs_minecraft_engine_entity_motion_state::MotionHold;
use mcrs_minecraft_engine_entity_motion_state::MotionId;
use mcrs_minecraft_engine_entity_motion_state::Movers;
use mcrs_minecraft_engine_health::type_max_health;
use mcrs_minecraft_engine_mob::Mob;
use mcrs_minecraft_engine_mob_ai::MobAiState;
use mcrs_minecraft_engine_physics_fixtures::FLOOR;
use mcrs_minecraft_engine_physics_fixtures::StillAi;
use mcrs_minecraft_engine_physics_fixtures::TestScene;
use mcrs_minecraft_engine_physics_fixtures::mob_start;
use mcrs_minecraft_engine_tick::PaceEdit;
use mcrs_minecraft_engine_tick::TickPace;
use mcrs_minecraft_entity_data_key::registry_keys::DamageType;
use mcrs_minecraft_entity_key::{EntityId, EntityUuid};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_mob_control::Navigation;
use mcrs_minecraft_motion_state::{MoveInput, OnGround, Steering, Transform, WantedRotation};
use mcrs_minecraft_resource_id::Id;

const DAMAGE: Id<DamageType> = Id::checked(0, 8).expect("an id");

fn pig(scene: &mut TestScene, id: u32, position: DVec3) -> Entity {
    let key = EntityUuid::from_u128(u128::from(id));
    let health = type_max_health(EntityType::Pig);
    scene.spawn_with_health(
        EntityId(id),
        key,
        mob_start(position),
        EntityType::Pig,
        health,
    )
}

fn position(scene: &TestScene, entity: Entity) -> DVec3 {
    scene.state(entity).expect("the pig stays").position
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
    (scene.states().into_iter())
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

#[test]
fn mobs_of_one_tick_take_ids_in_command_order_and_a_death_despawns_one() {
    let mut scene = TestScene::new(1, 0, 0, 1);
    let [first, second] = [(9, 5.5), (3, 9.5)].map(|(uuid, x)| {
        let world = scene.app.world_mut();
        let mob = world
            .commands()
            .spawn(pig_bundle(uuid, DVec3::new(x, f64::from(FLOOR), 5.5)))
            .id();
        world.flush();
        mob
    });
    let world = scene.app.world();
    let ids = [first, second].map(|entity| world.get::<MotionId>(entity).map(|id| id.0));
    assert_eq!(
        ids,
        [Some(EntityId(2)), Some(EntityId(4))],
        "ids in command order, before a system runs"
    );
    let index = world.resource::<EntityIndex>();
    assert_eq!(
        [9, 3].map(|uuid| index.get(EntityUuid::from_u128(uuid))),
        [Some(first), Some(second)]
    );
    scene.step();
    assert_eq!(scene.states().len(), 2);

    scene
        .hit(second, Hit::new(100.0, DamageSource::of(DAMAGE)))
        .expect("the mob has a key and a body");
    scene.step();
    let outcome = (scene.app.world().resource::<Messages<Damaged>>())
        .iter_current_update_messages()
        .find(|damaged| damaged.target == second)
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
        world.get_entity(second).is_err(),
        "the dead mob is despawned"
    );
    assert_eq!(
        world
            .resource::<EntityIndex>()
            .get(EntityUuid::from_u128(3)),
        None,
        "its UUID is free"
    );

    scene.app.world_mut().despawn(first);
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

fn pig_bundle(uuid: u128, at: DVec3) -> impl Bundle {
    (
        Mob,
        EntityType::Pig,
        EntityUuid::from_u128(uuid),
        Transform {
            translation: at,
            ..Transform::IDENTITY
        },
    )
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
    let entities: Vec<Entity> = (1..)
        .zip(&rows)
        .zip(&starts)
        .map(|((uuid, row), start)| {
            let at = *start + DVec3::Y * row.height;
            let world = scene.app.world_mut();
            let pig = (NoAi(true), OnGround(row.on_ground), pig_bundle(uuid, at));
            let pig = world.commands().spawn(pig).id();
            world.flush();
            pig
        })
        .collect();
    for _ in 0..21 {
        scene.step();
    }
    for ((row, start), entity) in rows.iter().zip(&starts).zip(entities) {
        let state = scene.state(entity).expect("the pig stays");
        assert_eq!(
            state.position,
            *start + DVec3::Y * row.height,
            "{}: the pig does no travel step",
            row.name
        );
        assert_eq!(
            state.flags.on_ground, row.on_ground,
            "{}: the flag of the birth stays",
            row.name
        );
    }
}
