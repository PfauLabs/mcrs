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
use mcrs_minecraft_chunk::ChunkBlocks;
use mcrs_minecraft_collision_query::Tables;
use mcrs_minecraft_engine_block_update::BlockPlaced;
use mcrs_minecraft_engine_dimension::{Dimension, DimensionTypeConfig};
use mcrs_minecraft_engine_entity_motion::Body;
use mcrs_minecraft_engine_entity_motion::BodyStart;
use mcrs_minecraft_engine_entity_motion::Expired;
use mcrs_minecraft_engine_entity_motion::Rest;
use mcrs_minecraft_engine_entity_motion::spawn_server_body;
use mcrs_minecraft_engine_entity_motion_state::MotionKind;
use mcrs_minecraft_engine_entity_motion_state::StepOutcome;
use mcrs_minecraft_engine_mob::PhysicsTables;
use mcrs_minecraft_engine_physics::EntityMotionPlugin;
use mcrs_minecraft_engine_section::{SectionIndex, SectionStates, Ticking};
use mcrs_minecraft_engine_tick::{BirthClock, TickSet};
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_tick::RestState;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_motion_state::Age;
use mcrs_minecraft_motion_state::BodyState;
use mcrs_minecraft_motion_state::MotionRow;
use mcrs_minecraft_physics_fixtures::TestBlocks;
use mcrs_minecraft_random_tick::BlockUpdateFlags;
use mcrs_voxel::{BlockPos, BlockStateId, SectionPos};

fn app(floor: fn(&TestBlocks) -> BlockStateId) -> App {
    ComputeTaskPool::get_or_init(TaskPool::default);
    let blocks = TestBlocks::new();
    let floor = floor(&blocks);
    let mut app = App::new();
    app.configure_sets(
        FixedUpdate,
        (
            TickSet::DomainInput,
            TickSet::ClientInput,
            TickSet::Simulate,
            TickSet::WorldWrite,
            TickSet::Project,
            TickSet::Output,
        )
            .chain(),
    )
    .insert_resource(PhysicsTables::new(Tables::new(blocks.table)))
    .add_plugins(EntityMotionPlugin);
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

fn spawn(world: &mut World, entity_type: EntityType, row: MotionRow, position: DVec3) -> Entity {
    let body = BodyState {
        position,
        ..BodyState::default()
    };
    let entity = world.spawn((MotionKind(row), Age::new(0))).id();
    spawn_server_body(
        world.commands().entity(entity),
        EntityUuid::from_u128(7),
        entity_type,
        BodyStart::other(body),
    );
    world.flush();
    entity
}

fn tick(app: &mut App) {
    app.world_mut().run_schedule(FixedFirst);
    app.world_mut().run_schedule(FixedUpdate);
}

fn rest_of(app: &App, entity: Entity) -> RestState {
    *app.world()
        .get::<Rest>(entity)
        .expect("a moving entity")
        .state()
}

#[test]
fn a_block_placed_under_a_resting_item_wakes_it() {
    let mut app = app(|blocks| blocks.stone);
    let item = spawn(
        app.world_mut(),
        EntityType::Item,
        MotionRow::item(),
        DVec3::new(0.5, 0.0, 0.5),
    );
    for _ in 0..100 {
        tick(&mut app);
    }
    let rest = rest_of(&app, item);
    assert!(
        matches!(rest, RestState::Resting(_)),
        "the item rests: {rest:?}"
    );

    let stone = TestBlocks::new().stone;
    app.world_mut().write_message(BlockPlaced {
        chunk: Entity::PLACEHOLDER,
        chunk_pos: SectionPos::new(0, -1, 0),
        block_pos: BlockPos::new(0, -1, 0),
        old_state: stone,
        new_state: stone,
        flags: BlockUpdateFlags::empty(),
    });
    tick(&mut app);

    let rest = rest_of(&app, item);
    assert!(
        !matches!(rest, RestState::Resting(_)),
        "the item wakes: {rest:?}"
    );
}

#[test]
fn an_item_loaded_past_its_lifetime_expires_on_its_first_step() {
    let mut app = app(|blocks| blocks.stone);
    let row = MotionRow::item();
    let lifetime = row.lifetime.expect("an item has a lifetime");
    let item = spawn(
        app.world_mut(),
        EntityType::Item,
        row,
        DVec3::new(0.5, 2.0, 0.5),
    );
    app.world_mut()
        .entity_mut(item)
        .insert(Age::new(lifetime + 10));
    tick(&mut app);

    let expired: Vec<Entity> = app
        .world()
        .resource::<Expired>()
        .entries()
        .iter()
        .map(|expiry| expiry.entity)
        .collect();
    assert_eq!(expired, [item], "the overdue item expires");
}

#[test]
fn entity_in_unloaded_section_is_not_stepped_and_outcome_says_so() {
    let mut app = app(|blocks| blocks.stone);
    let start = DVec3::new(100.5, 3.0, 0.5);
    let unloaded = spawn(
        app.world_mut(),
        EntityType::FallingBlock,
        MotionRow::falling_block(),
        start,
    );
    let loaded = spawn(
        app.world_mut(),
        EntityType::FallingBlock,
        MotionRow::falling_block(),
        DVec3::new(0.5, 3.0, 0.5),
    );
    tick(&mut app);

    let clock = *app.world().resource::<BirthClock>();
    let outcome = |entity| *app.world().get::<StepOutcome>(entity).expect("an outcome");
    assert!(
        outcome(loaded).is_of(clock.0),
        "the loaded entity is stepped"
    );
    assert!(
        !outcome(unloaded).is_of(clock.0),
        "the outcome tells that the entity was not stepped"
    );
    assert_eq!(
        app.world()
            .get::<Body>(unloaded)
            .map(|body| body.state().position),
        Some(start),
        "it does not move"
    );
}
