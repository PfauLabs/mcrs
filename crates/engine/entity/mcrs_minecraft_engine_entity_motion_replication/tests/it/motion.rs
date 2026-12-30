use bevy_app::App;
use bevy_app::FixedFirst;
use bevy_app::FixedUpdate;
use bevy_ecs::entity::Entity;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::LogLevel;
use bevy_ecs::schedule::ScheduleBuildSettings;
use bevy_ecs::world::World;
use bevy_tasks::ComputeTaskPool;
use bevy_tasks::TaskPool;
use glam::DVec3;
use mcrs_engine_tile_delta::EntityEvent;
use mcrs_minecraft_chunk::ChunkBlocks;
use mcrs_minecraft_collision_query::Tables;
use mcrs_minecraft_core::Baked;
use mcrs_minecraft_engine_dimension::{Dimension, DimensionTypeConfig, EntityIdCounter};
use mcrs_minecraft_engine_entity_motion::BodyStart;
use mcrs_minecraft_engine_entity_motion::NoGravity;
use mcrs_minecraft_engine_entity_motion::remove_transform_and_motion;
use mcrs_minecraft_engine_entity_motion_replication::Appearance;
use mcrs_minecraft_engine_entity_motion_replication::EntityMotionReplicationPlugin;
use mcrs_minecraft_engine_entity_motion_state::MotionHold;
use mcrs_minecraft_engine_entity_motion_state::MotionId;
use mcrs_minecraft_engine_entity_motion_state::Movers;
use mcrs_minecraft_engine_entity_motion_state::StepOutcome;
use mcrs_minecraft_engine_mob::MobPublish;
use mcrs_minecraft_engine_physics::EntityMotionPlugin;
use mcrs_minecraft_engine_physics_fixtures::spawn_server_entity;
use mcrs_minecraft_engine_physics_fixtures::{moving_state, rest_of, spawn_moving};
use mcrs_minecraft_engine_section::{SectionIndex, SectionStates, Ticking};
use mcrs_minecraft_engine_shared::TileEvents;
use mcrs_minecraft_engine_tick::TickSet;
use mcrs_minecraft_engine_world::DimensionPlugin;
use mcrs_minecraft_entity_key::EntityId;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_tick::RestState;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_motion_state::{Age, BodyState, Rotation, Transform, Velocity};
use mcrs_minecraft_physics_fixtures::TestBlocks;
use mcrs_minecraft_protocol_field::entity::MobLooks;
use mcrs_minecraft_replication::MobReport;
use mcrs_minecraft_replication::MobState;
use mcrs_minecraft_replication::ReplicationData;
use mcrs_minecraft_replication::SpawnLook;
use mcrs_voxel::{BlockStateId, SectionPos};

pub(crate) fn app(floor: fn(&TestBlocks) -> BlockStateId) -> App {
    ComputeTaskPool::get_or_init(TaskPool::default);
    let blocks = TestBlocks::new();
    let floor = floor(&blocks);
    let mut app = App::new();
    app.configure_sets(
        FixedUpdate,
        (
            TickSet::DomainInput,
            TickSet::ClientInput,
            TickSet::Decide,
            TickSet::Simulate,
            TickSet::WorldWrite,
            TickSet::Project,
            TickSet::Output,
        )
            .chain(),
    )
    .configure_sets(FixedUpdate, MobPublish.in_set(TickSet::Project))
    .init_resource::<EntityIdCounter>()
    .insert_resource(Baked::new(Tables::new(blocks.table)))
    .add_plugins((
        DimensionPlugin,
        EntityMotionPlugin,
        EntityMotionReplicationPlugin,
    ));
    app.edit_schedule(FixedUpdate, |schedule| {
        schedule.set_build_settings(ScheduleBuildSettings {
            ambiguity_detection: LogLevel::Error,
            ..ScheduleBuildSettings::default()
        });
    });
    let world = app.world_mut();
    let mut index = SectionIndex::new();
    for x in -1..=1 {
        for z in -1..=1 {
            for y in -4..=3 {
                let state = if y < 0 { floor } else { BlockStateId::AIR };
                let pos = SectionPos::new(x, y, z);
                let section = world.spawn_empty().id();
                index.insert(pos, section);
                index.land(
                    pos,
                    section,
                    ChunkBlocks::new(SectionStates::homogeneous(state)),
                    None,
                    Ticking::Static,
                );
            }
        }
    }
    world.spawn((Dimension, DimensionTypeConfig::new(-64, 384), index));
    app
}

fn spawn(world: &mut World, entity_type: EntityType, position: DVec3) -> Entity {
    let entity = spawn_moving(world, entity_type, position);
    world.entity_mut(entity).insert(Appearance {
        look: SpawnLook::Mob(MobLooks::default()),
    });
    entity
}

fn tick(app: &mut App) -> Vec<&'static str> {
    let world = app.world_mut();
    world.run_schedule(FixedFirst);
    world.run_schedule(FixedUpdate);
    let deltas = world.resource_mut::<TileEvents>().take();
    let mut kinds = Vec::new();
    for delta in deltas.tiles {
        for event in delta.events {
            kinds.push(match event.event {
                EntityEvent::Spawn(_) => "spawn",
                EntityEvent::Move(_) => "move",
                EntityEvent::Data(_) => "data",
                EntityEvent::Enter { .. } => "enter",
                EntityEvent::Leave { .. } => "leave",
                EntityEvent::Hide => "hide",
                EntityEvent::Show => "show",
                EntityEvent::Respawn => "respawn",
                EntityEvent::Despawn => "despawn",
            });
        }
    }
    kinds
}

#[test]
fn a_falling_block_lands_on_the_floor_and_falls_silent_at_rest() {
    let mut app = app(|blocks| blocks.stone);
    let block = spawn(
        app.world_mut(),
        EntityType::FallingBlock,
        DVec3::new(0.5, 3.0, 0.5),
    );
    let mut ticks = Vec::new();
    for _ in 0..60 {
        let events = tick(&mut app);
        let step = *app.world().get::<StepOutcome>(block).expect("a step");
        ticks.push((
            events,
            step,
            moving_state(app.world(), block).expect("a moving entity"),
        ));
    }

    assert_eq!(
        ticks[0].0,
        ["spawn", "move"],
        "the first tick spawns the entity, then moves it"
    );
    let landing = ticks
        .iter()
        .position(|(_, step, _)| step.kernel.landed)
        .expect("the block lands");
    assert!(ticks[landing].2.flags.on_ground, "it lands on the ground");
    let last_event = ticks
        .iter()
        .rposition(|(events, _, _)| !events.is_empty())
        .expect("events");
    assert!(last_event >= landing, "the landing is published");
    for (at, (events, _, _)) in ticks.iter().enumerate().take(last_event + 1).skip(1) {
        assert_eq!(events, &["move"], "tick {at} moves the block");
    }
    assert!(
        last_event + 20 < ticks.len(),
        "the block rests and publishes nothing after tick {last_event}"
    );
    let rested = rest_of(app.world(), block).expect("a moving entity");
    assert!(matches!(rested, RestState::Resting(_)), "{rested:?}");
    assert_eq!(
        moving_state(app.world(), block)
            .expect("a moving entity")
            .position
            .y,
        0.0,
        "it rests on the floor"
    );
}

#[test]
fn an_item_at_rest_on_the_floor_publishes_nothing() {
    let mut app = app(|blocks| blocks.stone);
    let item = spawn(app.world_mut(), EntityType::Item, DVec3::new(0.5, 0.0, 0.5));
    for _ in 0..100 {
        tick(&mut app);
    }
    let rest = rest_of(app.world(), item).expect("a moving entity");
    assert!(
        matches!(rest, RestState::Resting(_)),
        "the item rests: {rest:?}"
    );

    for at in 0..40 {
        assert_eq!(
            tick(&mut app),
            [""; 0],
            "tick {at} at rest publishes nothing"
        );
    }
}

#[test]
fn an_item_that_bounces_on_slime_reports_the_bounce_in_that_tick_only() {
    let mut app = app(|blocks| blocks.slime);
    let item = spawn(app.world_mut(), EntityType::Item, DVec3::new(0.5, 3.0, 0.5));
    tick(&mut app);
    let mut bounces = 0;
    for at in 1..60 {
        let before = moving_state(app.world(), item)
            .expect("a moving entity")
            .velocity
            .y;
        app.world_mut().run_schedule(FixedFirst);
        app.world_mut().run_schedule(FixedUpdate);
        let deltas = app.world_mut().resource_mut::<TileEvents>().take();
        let after = moving_state(app.world(), item)
            .expect("a moving entity")
            .velocity
            .y;
        let reported = deltas
            .tiles
            .iter()
            .flat_map(|delta| &delta.events)
            .find_map(|event| match &event.event {
                EntityEvent::Move(ReplicationData::Mob(MobReport::Move(state))) => {
                    Some(state.bounced)
                }
                _ => None,
            });
        let turned_up = before <= 0.0 && after > 0.0;
        if turned_up {
            assert_eq!(
                reported,
                Some(true),
                "tick {at} reports its bounce: velocity {before} to {after}"
            );
            bounces += 1;
        } else if let Some(bounced) = reported {
            assert!(
                !bounced,
                "tick {at} does not bounce: velocity {before} to {after}"
            );
        }
    }
    assert!(bounces > 0, "the item bounces on the slime block");
}

#[test]
fn a_step_that_bounces_is_always_a_mover() {
    let mut app = app(|blocks| blocks.slime);
    let item = spawn(app.world_mut(), EntityType::Item, DVec3::new(0.5, 3.0, 0.5));
    let mut bounces = 0;
    for at in 0..60 {
        tick(&mut app);
        let bounced = app
            .world()
            .get::<StepOutcome>(item)
            .is_some_and(|outcome| outcome.kernel.bounced);
        if bounced {
            assert!(
                app.world().resource::<Movers>().entities().contains(&item),
                "tick {at} bounces and publishes the item"
            );
            bounces += 1;
        }
    }
    assert!(bounces > 0, "the item bounces on the slime block");
}

#[test]
fn an_entity_without_an_appearance_waits_unseen_and_spawns_with_it() {
    let mut app = app(|blocks| blocks.stone);
    let block = spawn_moving(
        app.world_mut(),
        EntityType::FallingBlock,
        DVec3::new(0.5, 3.0, 0.5),
    );

    assert!(tick(&mut app).is_empty(), "no event without an appearance");
    assert!(app.world().get::<MotionId>(block).is_none(), "no id");

    app.world_mut().entity_mut(block).insert(Appearance {
        look: SpawnLook::Mob(MobLooks::default()),
    });
    assert_eq!(tick(&mut app), ["spawn", "move"]);
}

#[test]
fn an_entity_with_an_appearance_spawns_each_time_that_it_gets_its_motion() {
    let mut app = app(|blocks| blocks.stone);
    let block = app
        .world_mut()
        .spawn(Appearance {
            look: SpawnLook::Mob(MobLooks::default()),
        })
        .id();
    assert!(tick(&mut app).is_empty(), "no event without motion");
    assert!(app.world().get::<MotionId>(block).is_none(), "no id");

    let mut ids = Vec::new();
    for expected in [&["spawn", "move"][..], &["despawn", "spawn", "move"]] {
        let world = app.world_mut();
        remove_transform_and_motion(world.commands().entity(block));
        spawn_server_entity(
            world.commands().entity(block),
            EntityUuid::from_u128(7),
            EntityType::FallingBlock,
            BodyStart::new(BodyState {
                position: DVec3::new(0.5, 3.0, 0.5),
                ..BodyState::default()
            }),
        );
        world.flush();
        assert_eq!(tick(&mut app), expected);
        ids.push(*app.world().get::<MotionId>(block).unwrap());
    }
    assert_ne!(ids[0], ids[1], "a new motion takes a new id");
}

#[test]
fn falling_block_spawn_shows_start_then_first_step_as_move() {
    let mut app = app(|blocks| blocks.stone);
    let start = DVec3::new(0.5, 3.0, 0.5);
    spawn(app.world_mut(), EntityType::FallingBlock, start);

    app.world_mut().run_schedule(FixedFirst);
    app.world_mut().run_schedule(FixedUpdate);

    let deltas = app.world_mut().resource_mut::<TileEvents>().take();
    let states: Vec<(&str, DVec3, DVec3)> = deltas
        .tiles
        .iter()
        .flat_map(|delta| &delta.events)
        .filter_map(|event| match &event.event {
            EntityEvent::Spawn(ReplicationData::Mob(MobReport::Spawn(spawn))) => {
                Some(("spawn", spawn.state.position, spawn.state.velocity))
            }
            EntityEvent::Move(ReplicationData::Mob(MobReport::Move(state))) => {
                Some(("move", state.position, state.velocity))
            }
            _ => None,
        })
        .collect();
    let [
        ("spawn", spawned, spawn_velocity),
        ("move", moved, move_velocity),
    ] = states[..]
    else {
        panic!("a spawn, then a move: {states:?}");
    };
    assert_eq!(
        (spawned, spawn_velocity),
        (start, DVec3::ZERO),
        "FBK-SPN-001: the spawn shows the state before the first step"
    );
    assert!(
        moved.y < start.y && move_velocity.y < 0.0,
        "the move shows the first step: {moved:?}, {move_velocity:?}"
    );
}

fn moves(app: &mut App) -> Vec<DVec3> {
    move_states(app)
        .into_iter()
        .map(|state| state.position)
        .collect()
}

fn move_states(app: &mut App) -> Vec<MobState> {
    app.world_mut().run_schedule(FixedFirst);
    app.world_mut().run_schedule(FixedUpdate);
    let deltas = app.world_mut().resource_mut::<TileEvents>().take();
    deltas
        .tiles
        .iter()
        .flat_map(|delta| &delta.events)
        .filter_map(|event| match &event.event {
            EntityEvent::Move(ReplicationData::Mob(MobReport::Move(state))) => Some(*state),
            _ => None,
        })
        .collect()
}

#[test]
fn the_turn_of_an_entity_that_is_not_living_reaches_the_viewers() {
    let mut app = app(|blocks| blocks.stone);
    let item = spawn(app.world_mut(), EntityType::Item, DVec3::new(0.5, 3.0, 0.5));
    app.world_mut().entity_mut(item).insert(NoGravity(true));
    for _ in 0..5 {
        tick(&mut app);
    }

    let mut transform = (app.world_mut().get_mut::<Transform>(item)).expect("a moving entity");
    transform.rotation = Rotation::new(90.0, 30.0);

    let turns: Vec<_> = move_states(&mut app)
        .iter()
        .map(|state| Rotation::new(state.yaw, state.pitch))
        .collect();
    assert_eq!(turns, [Rotation::new(90.0, 30.0)]);
}

#[test]
fn a_write_of_another_system_to_an_entity_at_rest_is_published_once() {
    let mut app = app(|blocks| blocks.stone);
    let block = spawn(
        app.world_mut(),
        EntityType::FallingBlock,
        DVec3::new(0.5, 3.0, 0.5),
    );
    app.world_mut().entity_mut(block).insert(NoGravity(true));
    for _ in 0..5 {
        tick(&mut app);
    }
    assert!(moves(&mut app).is_empty(), "the block floats still");

    let teleport = DVec3::new(1.5, 3.0, 0.5);
    let mut transform = (app.world_mut().get_mut::<Transform>(block)).expect("a moving entity");
    transform.translation = teleport;

    assert_eq!(moves(&mut app), [teleport], "the write reaches the viewers");
    assert!(moves(&mut app).is_empty(), "the write is published once");
}

#[test]
fn a_write_to_a_held_entity_at_rest_wakes_it_after_the_release() {
    let mut app = app(|blocks| blocks.stone);
    let block = spawn(
        app.world_mut(),
        EntityType::FallingBlock,
        DVec3::new(0.5, 3.0, 0.5),
    );
    for _ in 0..60 {
        tick(&mut app);
    }
    let rest = rest_of(app.world(), block).expect("a moving entity");
    assert!(
        matches!(rest, RestState::Resting(_)),
        "the block rests: {rest:?}"
    );

    app.world_mut().entity_mut(block).insert(MotionHold);
    let mut velocity = (app.world_mut().get_mut::<Velocity>(block)).expect("a moving entity");
    velocity.0 = DVec3::new(0.0, 0.5, 0.0);
    tick(&mut app);
    app.world_mut().entity_mut(block).remove::<MotionHold>();
    tick(&mut app);

    assert!(
        moving_state(app.world(), block)
            .expect("a moving entity")
            .position
            .y
            > 0.0,
        "the write survives the hold and lifts the block"
    );
}

#[derive(Clone, Copy, Debug)]
enum IdOrder {
    BeforeEntity,
    AfterEntity,
}

#[test]
fn an_entity_without_an_age_steps_whichever_order_its_id_and_motion_come_in() {
    for order in [IdOrder::BeforeEntity, IdOrder::AfterEntity] {
        let mut app = app(|blocks| blocks.stone);
        let start = DVec3::new(0.5, 3.0, 0.5);
        let world = app.world_mut();
        let entity = world.spawn_empty().id();
        let numbered = MotionId(EntityId(900));
        let body = BodyStart::new(BodyState {
            position: start,
            ..BodyState::default()
        });
        if matches!(order, IdOrder::BeforeEntity) {
            world.entity_mut(entity).insert(numbered);
        }
        spawn_server_entity(
            world.commands().entity(entity),
            EntityUuid::from_u128(7),
            EntityType::FallingBlock,
            body,
        );
        world.flush();
        if matches!(order, IdOrder::AfterEntity) {
            world.entity_mut(entity).insert(numbered);
        }

        for _ in 0..5 {
            tick(&mut app);
        }

        let world = app.world();
        assert!(world.get::<Age>(entity).is_some(), "{order:?}: no age");
        assert!(
            entity_y(&app, entity) < start.y,
            "{order:?}: it did not fall"
        );
    }
}

fn entity_y(app: &App, entity: Entity) -> f64 {
    moving_state(app.world(), entity)
        .expect("a moving entity")
        .position
        .y
}
