use bevy_app::App;
use bevy_app::FixedFirst;
use bevy_app::FixedUpdate;
use bevy_ecs::entity::Entity;
use bevy_ecs::resource::Resource;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::LogLevel;
use bevy_ecs::schedule::ScheduleBuildSettings;
use bevy_ecs::system::{Query, ResMut};
use bevy_ecs::world::Ref;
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
use mcrs_minecraft_engine_entity_motion::motion_row;
use mcrs_minecraft_engine_entity_motion::spawn_server_body;
use mcrs_minecraft_engine_entity_motion_state::ticked;
use mcrs_minecraft_engine_entity_motion_state::{BodyRequest, BodyWrite, RequestAttempt};
use mcrs_minecraft_engine_mob::PhysicsTables;
use mcrs_minecraft_engine_physics::EntityMotionPlugin;
use mcrs_minecraft_engine_section::{SectionIndex, SectionStates, Ticking};
use mcrs_minecraft_engine_tick::TickSet;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_key::RequestOrder;
use mcrs_minecraft_entity_tick::RestState;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_motion_state::Age;
use mcrs_minecraft_motion_state::BodyState;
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

fn spawn(world: &mut World, entity_type: EntityType, position: DVec3) -> Entity {
    let body = BodyState {
        position,
        ..BodyState::default()
    };
    let entity = world.spawn(Age::new(0)).id();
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
    let item = spawn(app.world_mut(), EntityType::Item, DVec3::new(0.5, 0.0, 0.5));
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
fn a_body_loaded_past_its_lifetime_expires_on_its_first_step_except_an_item_of_the_server() {
    for (entity_type, expires) in [(EntityType::ExperienceOrb, true), (EntityType::Item, false)] {
        let mut app = app(|blocks| blocks.stone);
        let lifetime = motion_row(entity_type)
            .and_then(|row| row.lifetime)
            .expect("the row has a lifetime");
        let body = spawn(app.world_mut(), entity_type, DVec3::new(0.5, 2.0, 0.5));
        app.world_mut()
            .entity_mut(body)
            .insert(Age::new(lifetime + 10));
        tick(&mut app);

        let expired: Vec<Entity> = app
            .world()
            .resource::<Expired>()
            .entries()
            .iter()
            .map(|expiry| expiry.entity)
            .collect();
        let expected: &[Entity] = if expires { &[body] } else { &[] };
        assert_eq!(expired, expected, "{entity_type:?}");
    }
}

#[derive(Resource, Default)]
struct Ticked(Vec<(Entity, bool)>);

fn record_ticked(bodies: Query<(Entity, Ref<Age>)>, mut seen: ResMut<Ticked>) {
    seen.0.clear();
    seen.0
        .extend(bodies.iter().map(|(entity, age)| (entity, ticked(&age))));
    seen.0.sort_unstable();
}

#[test]
fn a_body_inserted_with_an_age_above_zero_is_not_ticked_until_its_first_step() {
    let mut app = app(|blocks| blocks.stone);
    app.init_resource::<Ticked>()
        .add_systems(FixedUpdate, record_ticked.in_set(TickSet::Project));
    let start = DVec3::new(100.5, 3.0, 0.5);
    let unloaded = spawn(app.world_mut(), EntityType::FallingBlock, start);
    let loaded = spawn(
        app.world_mut(),
        EntityType::FallingBlock,
        DVec3::new(0.5, 3.0, 0.5),
    );
    for body in [unloaded, loaded] {
        app.world_mut().entity_mut(body).insert(Age::new(100));
    }
    let seen = |app: &mut App| {
        tick(app);
        app.world().resource::<Ticked>().0.clone()
    };
    let mut expected = [(unloaded, false), (loaded, true)];
    expected.sort_unstable();
    assert_eq!(seen(&mut app), expected, "only the loaded body steps");
    assert_eq!(
        app.world()
            .get::<Body>(unloaded)
            .map(|body| body.state().position),
        Some(start),
        "the unloaded body does not move"
    );
    assert_eq!(
        seen(&mut app),
        expected,
        "the insert is not a step in a later tick"
    );

    let teleport = |app: &mut App, position: DVec3| {
        app.world_mut().write_message(BodyRequest {
            target: unloaded,
            order: RequestOrder::Arrival,
            write: BodyWrite::Position(position),
            attempt: RequestAttempt::First,
        });
    };
    teleport(&mut app, DVec3::new(100.5, 3.0, 2.5));
    assert_eq!(
        seen(&mut app),
        expected,
        "a teleport that does not step is not a tick"
    );
    teleport(&mut app, DVec3::new(0.5, 3.0, 2.5));
    let mut stepped = [(unloaded, true), (loaded, true)];
    stepped.sort_unstable();
    assert_eq!(
        seen(&mut app),
        stepped,
        "the body moved into a loaded section steps and ticks"
    );
    assert_eq!(
        app.world().get::<Age>(unloaded).map(|age| age.get()),
        Some(101)
    );
}
