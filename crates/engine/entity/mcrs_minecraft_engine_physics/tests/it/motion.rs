use bevy_app::App;
use bevy_app::FixedFirst;
use bevy_app::FixedUpdate;
use bevy_ecs::entity::Entity;
use bevy_ecs::query::With;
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
use mcrs_minecraft_collision_query::Tables;
use mcrs_minecraft_core::Baked;
use mcrs_minecraft_engine_block_update::BlockPlaced;
use mcrs_minecraft_engine_dimension::{Dimension, DimensionTypeConfig, InDimension};
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_engine_entity_motion::Expired;
use mcrs_minecraft_engine_entity_motion::motion_row;
use mcrs_minecraft_engine_entity_motion_state::ticked;
use mcrs_minecraft_engine_physics::EntityMotionPlugin;
use mcrs_minecraft_engine_physics_fixtures::{load_section, rest_of, spawn_moving};
use mcrs_minecraft_engine_section::{
    ColumnIndex, InSection, SectionIndex, SectionStage, SectionStageChanged,
};
use mcrs_minecraft_engine_tick::TickSet;
use mcrs_minecraft_engine_world::DimensionPlugin;
use mcrs_minecraft_entity_tick::RestState;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_motion_state::Age;
use mcrs_minecraft_physics_fixtures::TestBlocks;
use mcrs_minecraft_random_tick::BlockUpdateFlags;
use mcrs_voxel::{BlockPos, BlockStateId, SectionPos};

fn app(floor: fn(&TestBlocks) -> BlockStateId) -> App {
    ComputeTaskPool::get_or_init(TaskPool::default);
    let blocks = TestBlocks::new();
    let floor = floor(&blocks);
    let mut app = App::new();
    app.insert_resource(Baked::new(Tables::new(blocks.table)))
        .add_plugins((DimensionPlugin, EntityMotionPlugin));
    app.edit_schedule(FixedUpdate, |schedule| {
        schedule.set_build_settings(ScheduleBuildSettings {
            ambiguity_detection: LogLevel::Error,
            ..ScheduleBuildSettings::default()
        });
    });
    let world = app.world_mut();
    let dimension = world
        .spawn((
            Dimension,
            DimensionTypeConfig::new(-64, 384),
            SectionIndex::new(),
            ColumnIndex::default(),
        ))
        .id();
    for x in -1..=1 {
        for z in -1..=1 {
            for y in -4..=3 {
                let state = if y < 0 { floor } else { BlockStateId::AIR };
                load_section(world, dimension, SectionPos::new(x, y, z), state);
            }
        }
    }
    app
}

fn tick(app: &mut App) {
    app.world_mut().run_schedule(FixedFirst);
    app.world_mut().run_schedule(FixedUpdate);
}

#[test]
fn a_block_placed_under_a_resting_item_wakes_it() {
    let mut app = app(|blocks| blocks.stone);
    let item = spawn_moving(app.world_mut(), EntityType::Item, DVec3::new(0.5, 0.0, 0.5));
    for _ in 0..100 {
        tick(&mut app);
    }
    let rest = rest_of(app.world(), item).expect("a moving entity");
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

    let rest = rest_of(app.world(), item).expect("a moving entity");
    assert!(
        !matches!(rest, RestState::Resting(_)),
        "the item wakes: {rest:?}"
    );
}

fn a_neighbouring_section_lands(world: &mut World, item: Entity) {
    world.entity_mut(item).remove::<InSection>();
    let dimension = world
        .query_filtered::<Entity, With<Dimension>>()
        .single(world)
        .expect("the app has one dimension");
    load_section(
        world,
        dimension,
        SectionPos::new(2, -1, 0),
        BlockStateId::AIR,
    );
}

fn a_neighbouring_section_leaves(world: &mut World, _item: Entity) {
    let at = SectionPos::new(0, -1, 0);
    let (section, dimension) = world
        .query::<(Entity, &SectionPos, &InDimension)>()
        .iter(world)
        .find_map(|(section, &pos, dimension)| (pos == at).then_some((section, dimension.0)))
        .expect("the section is loaded");
    world.entity_mut(section).insert(SectionStage::Unloading);
    world.write_message(SectionStageChanged {
        section,
        pos: at,
        dim: dimension,
        from: Some(SectionStage::Loaded),
        to: SectionStage::Unloading,
    });
}

#[test]
fn a_neighbouring_section_that_lands_or_leaves_wakes_a_resting_item() {
    let cases: [(&str, fn(&mut World, Entity)); 2] = [
        ("lands", a_neighbouring_section_lands),
        ("leaves", a_neighbouring_section_leaves),
    ];
    for (name, change) in cases {
        let mut app = app(|blocks| blocks.stone);
        let item = spawn_moving(
            app.world_mut(),
            EntityType::Item,
            DVec3::new(24.5, 0.0, 0.5),
        );
        for _ in 0..100 {
            tick(&mut app);
        }
        let rest = rest_of(app.world(), item).expect("a moving entity");
        assert!(matches!(rest, RestState::Resting(_)), "{name}: {rest:?}");

        change(app.world_mut(), item);
        tick(&mut app);

        assert_eq!(rest_of(app.world(), item), Some(RestState::Awake), "{name}");
    }
}

#[test]
fn an_entity_loaded_past_its_lifetime_expires_on_its_first_step_except_an_item_of_the_server() {
    let lifetime = motion_row(EntityType::ExperienceOrb)
        .and_then(|row| row.lifetime)
        .expect("the orb row has a lifetime");
    for (entity_type, expires) in [(EntityType::ExperienceOrb, true), (EntityType::Item, false)] {
        let mut app = app(|blocks| blocks.stone);
        let entity = spawn_moving(app.world_mut(), entity_type, DVec3::new(0.5, 2.0, 0.5));
        app.world_mut()
            .entity_mut(entity)
            .insert(Age::new(lifetime + 10));
        tick(&mut app);

        let expired: Vec<Entity> = app
            .world()
            .resource::<Expired>()
            .entries()
            .iter()
            .map(|expiry| expiry.entity)
            .collect();
        let expected: &[Entity] = if expires { &[entity] } else { &[] };
        assert_eq!(expired, expected, "{entity_type:?}");
    }
}

#[derive(Resource, Default)]
struct Ticked(Vec<(Entity, bool)>);

fn record_ticked(entities: Query<(Entity, Ref<Age>)>, mut seen: ResMut<Ticked>) {
    seen.0.clear();
    seen.0
        .extend(entities.iter().map(|(entity, age)| (entity, ticked(&age))));
    seen.0.sort_unstable();
}

#[test]
fn an_entity_inserted_with_an_age_above_zero_is_not_ticked_until_its_first_step() {
    let mut app = app(|blocks| blocks.stone);
    app.init_resource::<Ticked>()
        .add_systems(FixedUpdate, record_ticked.in_set(TickSet::Project));
    let start = DVec3::new(100.5, 3.0, 0.5);
    let unloaded = spawn_moving(app.world_mut(), EntityType::FallingBlock, start);
    let loaded = spawn_moving(
        app.world_mut(),
        EntityType::FallingBlock,
        DVec3::new(0.5, 3.0, 0.5),
    );
    for entity in [unloaded, loaded] {
        app.world_mut().entity_mut(entity).insert(Age::new(100));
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
            .get::<Transform>(unloaded)
            .map(|transform| transform.translation),
        Some(start),
        "the unloaded body does not move"
    );
    assert_eq!(
        seen(&mut app),
        expected,
        "the insert is not a step in a later tick"
    );

    let teleport = |app: &mut App, position: DVec3| {
        let mut transform = (app.world_mut().get_mut::<Transform>(unloaded)).expect("a body");
        transform.translation = position;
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
