use std::time::{Duration, Instant};

use bevy_app::{App, First};
use bevy_ecs::prelude::*;
use mcrs_minecraft_dimension_key::dimension_type_keys;
use mcrs_minecraft_dimension_key::registry_keys::Dimension;
use mcrs_minecraft_engine_cells::{DimCells, DimSubAppHandle};
use mcrs_minecraft_engine_dimension::{
    DimDespawnQueue, DimDespawnRequest, DimSpawnMode, DimSpawnQueue, DimSpawnRequest,
    RunningDimensions,
};
use mcrs_minecraft_engine_server::{
    drain_dim_despawn_queue, drain_dim_spawn_queue, take_dim_outputs,
};
use mcrs_minecraft_engine_world::WorldPlacement;
use mcrs_minecraft_resource::ResourceKeyBuf;

use crate::host_app;

const NETHER: &str = "minecraft:the_nether";

#[derive(Debug, PartialEq)]
struct Visible {
    labels: Vec<String>,
    running: Vec<String>,
    cells: usize,
}

impl Visible {
    fn of(dimensions: &[&str]) -> Self {
        let names: Vec<String> = dimensions.iter().map(|&name| name.to_owned()).collect();
        Self {
            labels: names.clone(),
            running: names,
            cells: dimensions.len(),
        }
    }

    fn now(app: &mut App) -> Self {
        let world = app.world_mut();
        let mut labels: Vec<String> = world
            .query_filtered::<&ResourceKeyBuf<Dimension>, With<DimSubAppHandle>>()
            .iter(world)
            .map(|key| key.as_str().to_owned())
            .collect();
        labels.sort();
        let running = world.resource::<RunningDimensions>();
        let mut running: Vec<String> = running
            .iter()
            .map(|dimension| dimension.key.as_str().to_owned())
            .collect();
        running.sort();
        Self {
            labels,
            running,
            cells: world.resource::<DimCells>().len(),
        }
    }
}

#[derive(Resource, Default)]
struct Ticks(u32);

fn running_server() -> App {
    let mut app = host_app::make_host_app();
    app.insert_resource(WorldPlacement::Thread);
    host_app::materialise_sub_apps(&mut app, &[("minecraft:overworld", "minecraft:overworld")]);
    assert_eq!(
        Visible::now(&mut app),
        Visible::of(&["minecraft:overworld"])
    );
    app
}

fn between_ticks(app: &mut App) {
    take_dim_outputs(app.world_mut());
    drain_dim_despawn_queue(app);
    drain_dim_spawn_queue(app);
}

fn tick(app: &mut App) {
    app.update();
    between_ticks(app);
}

fn ask_open(app: &mut App, dimension: &str) {
    app.world_mut()
        .resource_mut::<DimSpawnQueue>()
        .0
        .push(DimSpawnRequest {
            mode: DimSpawnMode::Background,
            dimension: dimension.parse().unwrap(),
            dimension_type: crate::support::dimension_type(dimension_type_keys::THE_NETHER),
        });
}

fn ask_close(app: &mut App, dimension: &str) {
    app.world_mut()
        .resource_mut::<DimDespawnQueue>()
        .0
        .push(DimDespawnRequest::Key(dimension.parse().unwrap()));
}

fn tick_until_open(app: &mut App, dimension: &str) {
    let started = Instant::now();
    while !Visible::now(app)
        .running
        .iter()
        .any(|open| open == dimension)
    {
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "{dimension} did not open"
        );
        tick(app);
    }
}

#[test]
fn a_dimension_that_opens_on_a_running_server_is_absent_until_it_lands_and_then_ticks() {
    let mut app = running_server();
    ask_open(&mut app, NETHER);
    between_ticks(&mut app);
    assert_eq!(
        Visible::now(&mut app),
        Visible::of(&["minecraft:overworld"])
    );

    tick_until_open(&mut app, NETHER);
    assert_eq!(
        Visible::now(&mut app),
        Visible::of(&["minecraft:overworld", NETHER])
    );

    let label = host_app::label_of(&app, NETHER);
    let sub_app = host_app::sub_app(&mut app, label);
    sub_app.init_resource::<Ticks>();
    sub_app.add_systems(First, |mut ticks: ResMut<Ticks>| ticks.0 += 1);
    tick(&mut app);
    tick(&mut app);
    assert!(host_app::world(&mut app, label).resource::<Ticks>().0 > 0);
}

#[test]
fn two_requests_for_one_dimension_open_it_once() {
    let mut app = running_server();
    ask_open(&mut app, NETHER);
    ask_open(&mut app, NETHER);
    between_ticks(&mut app);
    ask_open(&mut app, NETHER);
    tick_until_open(&mut app, NETHER);
    ask_open(&mut app, NETHER);
    ask_open(&mut app, "test:last");
    tick_until_open(&mut app, "test:last");
    assert_eq!(
        Visible::now(&mut app),
        Visible::of(&["minecraft:overworld", NETHER, "test:last"])
    );
}

#[test]
fn a_dimension_closed_while_it_opens_leaves_nothing_and_can_open_again() {
    let mut app = running_server();
    ask_open(&mut app, NETHER);
    between_ticks(&mut app);
    ask_close(&mut app, NETHER);
    ask_open(&mut app, "test:last");
    tick_until_open(&mut app, "test:last");
    assert_eq!(
        Visible::now(&mut app),
        Visible::of(&["minecraft:overworld", "test:last"])
    );

    ask_open(&mut app, NETHER);
    tick_until_open(&mut app, NETHER);
}
