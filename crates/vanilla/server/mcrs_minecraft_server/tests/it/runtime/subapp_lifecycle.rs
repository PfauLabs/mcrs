use bevy_app::App;
use bevy_app::{
    First, FixedUpdate, Last, PostStartup, PostUpdate, PreStartup, PreUpdate, Startup, Update,
};
use bevy_ecs::prelude::*;
use bevy_time::{Fixed, Time};
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_dimension_job_fixtures::{DimensionJobs, JobPoint, TickEndJobs};
use mcrs_minecraft_dimension_key::dimension_keys::{OVERWORLD, THE_NETHER};
use mcrs_minecraft_engine_cells::{DimSubAppHandle, apply_dim_edits, take_dim_outputs};
use mcrs_minecraft_engine_channel::DimClosed;
use mcrs_minecraft_engine_connection::ServerSideConnection;
use mcrs_minecraft_engine_dimension::{AddDimensionPlugins, Dimension, RunningDimensions};
use mcrs_minecraft_engine_dimensions::StartList;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_host::WorldClockHostPlugin;
use mcrs_minecraft_engine_registries::WorldClockPlugin;
use mcrs_minecraft_engine_server::close_dimensions;
use mcrs_minecraft_engine_session::{PlayerSessionCounter, Session};
use mcrs_minecraft_engine_shared::InboundPlayerSpawn;
use mcrs_minecraft_environment::{ClockTime, WorldClocks};
use mcrs_minecraft_environment_key::registry_keys::WorldClock as WorldClockKey;
use mcrs_minecraft_registries::{CurrentRegistries, Registries};
use mcrs_minecraft_resource::rl;
use mcrs_minecraft_resource_id::Id;
use mcrs_minecraft_resource_id::Resolver;

use crate::host_app;
use mcrs_minecraft_environment::WorldClock;

fn assert_is_isolated(world: &mut World, host_registry: &Registries) {
    let dimensions = world.query::<&Dimension>().iter(world).count();
    assert_eq!(
        dimensions, 1,
        "exactly one Dimension entity per sub-app world"
    );
    let held = world
        .get_resource::<CurrentRegistries>()
        .expect("CurrentRegistries resource present in sub-app");
    let block_names = |registries: &Registries| {
        let names = registries.names_of(rl!("minecraft:block"));
        names.map(std::ptr::from_ref)
    };
    assert_eq!(
        block_names(host_registry),
        block_names(held),
        "the registries must share the tables of the host"
    );
    assert!(
        world.get_resource::<Blocks>().is_some(),
        "the block definition corpus is present in the sub-app"
    );

    assert_eq!(world.query::<&Session>().iter(world).count(), 0);
    assert_eq!(
        world.query::<&ServerSideConnection>().iter(world).count(),
        0
    );
    assert!(!world.contains_resource::<PlayerSessionCounter>());
    assert!(!world.contains_resource::<StartList>());
}

#[test]
fn dim_sub_apps_are_isolated_worlds_that_come_and_go() {
    let mut app = host_app::make_host_app();
    for key in [OVERWORLD, THE_NETHER] {
        DimensionJobs::add_to(&mut app, key.into());
    }
    host_app::enqueue_spawn(&mut app, "minecraft:overworld", "minecraft:overworld");
    host_app::enqueue_spawn(&mut app, "minecraft:the_nether", "minecraft:the_nether");
    crate::host_app::spawn_enqueued(&mut app);
    assert_eq!(
        app.world().resource::<RunningDimensions>().iter().count(),
        2
    );

    let host_dimensions = app
        .world_mut()
        .query::<&Dimension>()
        .iter(app.world())
        .count();
    assert_eq!(
        host_dimensions, 0,
        "host world should hold zero Dimension entities"
    );

    let host_registry = Registries::clone(app.world().resource::<CurrentRegistries>());
    let mut q = app.world_mut().query::<(Entity, &DimSubAppHandle)>();
    let handles: Vec<Entity> = q.iter(app.world()).map(|(e, _)| e).collect();
    assert_eq!(handles.len(), 2, "one host-side handle entity per sub-app");

    let checks = handles.iter().map(|&label| {
        let host_registry = host_registry.clone();
        host_app::send_job(&app, label, JobPoint::TickStart, move |world| {
            assert_is_isolated(world, &host_registry);
        })
    });
    let checks: Vec<_> = checks.collect();
    app.update();
    for check in checks {
        check.take().expect("the dimension is an isolated world");
    }

    app.world_mut().despawn(handles[0]);
    close_dimensions(&mut app);
    let mut closed = Vec::new();
    for _ in 0..8 {
        app.update();
        let edits = take_dim_outputs(app.world_mut());
        apply_dim_edits(app.world_mut(), edits);
        let mut ended = app.world_mut().resource_mut::<Messages<DimClosed>>();
        closed.extend(ended.drain().map(|closed| closed.dim));
    }
    assert_eq!(
        closed,
        [handles[0]],
        "only the despawned dimension's world is removed"
    );
}

#[derive(Resource, Clone, Default, Debug, PartialEq, Eq)]
struct ScheduleHits {
    pre_startup: u32,
    startup: u32,
    post_startup: u32,
    first: u32,
    pre_update: u32,
    update: u32,
    post_update: u32,
    last: u32,
}

fn install_counters(sub_app: &mut App) {
    sub_app.init_resource::<ScheduleHits>();
    sub_app.world_mut().spawn(Player);
    sub_app.add_systems(PreStartup, |mut h: ResMut<ScheduleHits>| h.pre_startup += 1);
    sub_app.add_systems(Startup, |mut h: ResMut<ScheduleHits>| h.startup += 1);
    sub_app.add_systems(PostStartup, |mut h: ResMut<ScheduleHits>| {
        h.post_startup += 1;
    });
    sub_app.add_systems(First, |mut h: ResMut<ScheduleHits>| h.first += 1);
    sub_app.add_systems(PreUpdate, |mut h: ResMut<ScheduleHits>| h.pre_update += 1);
    sub_app.add_systems(Update, |mut h: ResMut<ScheduleHits>| h.update += 1);
    sub_app.add_systems(PostUpdate, |mut h: ResMut<ScheduleHits>| h.post_update += 1);
    sub_app.add_systems(Last, {
        (|mut h: ResMut<ScheduleHits>| h.last += 1).before(TickEndJobs)
    });
}

fn world_clock_count(app: &App) -> usize {
    app.world()
        .resource::<CurrentRegistries>()
        .registry::<WorldClock>()
        .expect("the world clock registry is loaded")
        .values()
        .len()
}

fn overworld_clock(app: &App) -> Id<WorldClockKey> {
    let overworld = mcrs_minecraft_environment_key::world_clock_keys::OVERWORLD;
    Resolver::id(
        &**app.world().resource::<CurrentRegistries>(),
        &overworld.into(),
    )
    .expect("the overworld clock is registered")
}

fn sub_app_clock(world: &World, overworld: Id<WorldClockKey>) -> ClockTime {
    *world
        .resource::<WorldClocks>()
        .get(overworld)
        .expect("the tick input carried the overworld clock into the sub-world")
}

fn main_clock(app: &App) -> ClockTime {
    *app.world()
        .resource::<WorldClocks>()
        .get(overworld_clock(app))
        .unwrap()
}

#[test]
fn a_dim_sub_app_runs_the_whole_pipeline_on_the_main_app_clocks() {
    let mut app = host_app::make_host_app();
    app.add_message::<InboundPlayerSpawn>();
    DimensionJobs::add_to(&mut app, OVERWORLD.into());
    app.add_dimension_plugin(install_counters);
    app.add_plugins((WorldClockPlugin, WorldClockHostPlugin));
    let mut clocks = WorldClocks::default();
    clocks.reconcile(world_clock_count(&app));
    app.insert_resource(clocks);
    host_app::drive_to_playing(&mut app);
    host_app::materialise_sub_apps(&mut app, &[("minecraft:overworld", "minecraft:overworld")]);
    let dim_label = app
        .world_mut()
        .query_filtered::<Entity, With<DimSubAppHandle>>()
        .single(app.world())
        .unwrap();
    let overworld = overworld_clock(&app);

    let before = main_clock(&app).total_ticks;
    for _ in 0..7 {
        app.world_mut().run_schedule(FixedUpdate);
    }
    let first = host_app::send_job(&app, dim_label, JobPoint::TickEnd, move |world| {
        let clock = sub_app_clock(world, overworld);
        let has_wall_clock =
            world.contains_resource::<Time>() || world.contains_resource::<Time<Fixed>>();
        world
            .resource_mut::<WorldClocks>()
            .get_mut(overworld)
            .unwrap()
            .total_ticks = 999_999;
        (clock, has_wall_clock)
    });
    app.update();
    let (clock, has_wall_clock) = first.take().expect("the dimension ran its tick");
    assert!(main_clock(&app).total_ticks >= before + 7);
    assert_eq!(clock, main_clock(&app));
    assert!(
        !has_wall_clock,
        "a dimension counts ticks and has no wall clock to read"
    );

    const PUMPS: u32 = 3;
    let mut hits = ScheduleHits::default();
    for _ in 1..PUMPS {
        app.world_mut().run_schedule(FixedUpdate);
        let seen = host_app::send_job(&app, dim_label, JobPoint::TickEnd, move |world| {
            let hits = world.resource::<ScheduleHits>().clone();
            (sub_app_clock(world, overworld), hits)
        });
        app.update();
        let (clock, counted) = seen.take().expect("the dimension ran its tick");
        assert_eq!(clock, main_clock(&app));
        assert_ne!(main_clock(&app).total_ticks, 999_999);
        hits = counted;
    }

    assert_eq!(
        hits,
        ScheduleHits {
            pre_startup: 1,
            startup: 1,
            post_startup: 1,
            first: PUMPS,
            pre_update: PUMPS,
            update: PUMPS,
            post_update: PUMPS,
            last: PUMPS,
        }
    );
}
