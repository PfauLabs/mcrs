use std::path::PathBuf;
use std::time::{Duration, Instant};

use bevy_app::{App, First};
use bevy_ecs::prelude::*;
use bevy_state::prelude::NextState;
use mcrs_minecraft_assets::AppState;
use mcrs_minecraft_dimension_key::dimension_type_keys;
use mcrs_minecraft_dimension_key::registry_keys::Dimension;
use mcrs_minecraft_engine_cells::{DimCells, DimSubAppHandle};
use mcrs_minecraft_engine_dimension::{RunningDimensions, WorldSave, WorldSource};
use mcrs_minecraft_engine_dimensions::{
    DimensionAction, DimensionAnswer, DimensionOutcome, DimensionStorage, DimensionTemplate,
    StartList,
};
use mcrs_minecraft_engine_server::{close_dimensions, open_dimensions, take_dim_outputs};
use mcrs_minecraft_engine_world::WorldPlacement;
use mcrs_minecraft_nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_resource::ResourceKeyBuf;
use mcrs_minecraft_save::SaveLock;
use mcrs_minecraft_world_preset::chunk_generator::{ChunkGenerator, FlatChunkGenerator};

use crate::dimension::dimension_list::scratch_world;
use crate::host_app;
use crate::support::{dimension_type, flat_template};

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
    close_dimensions(app);
    open_dimensions(app);
}

fn tick(app: &mut App) {
    app.update();
    between_ticks(app);
}

fn ask_open(app: &mut App, dimension: &str) {
    let template = crate::support::flat_template(dimension_type_keys::THE_NETHER);
    let action = DimensionAction::OpenOrCreate(Box::new(template));
    host_app::order_dimension(app, dimension, action);
}

fn tick_until_answered(app: &mut App) {
    let started = Instant::now();
    while !host_app::orders_are_answered(app) {
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "an order is not answered"
        );
        tick(app);
    }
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
    tick(&mut app);
    ask_open(&mut app, NETHER);
    tick_until_open(&mut app, NETHER);
    ask_open(&mut app, NETHER);
    ask_open(&mut app, "test:last");
    tick_until_answered(&mut app);
    assert_eq!(
        Visible::now(&mut app),
        Visible::of(&["minecraft:overworld", NETHER, "test:last"])
    );
}

#[test]
fn a_dimension_closed_while_it_opens_leaves_nothing_and_can_open_again() {
    let mut app = running_server();
    ask_open(&mut app, NETHER);
    tick(&mut app);
    host_app::order_dimension(&mut app, NETHER, DimensionAction::Close);
    ask_open(&mut app, "test:last");
    tick_until_answered(&mut app);
    assert_eq!(
        Visible::now(&mut app),
        Visible::of(&["minecraft:overworld", "test:last"])
    );

    ask_open(&mut app, NETHER);
    tick_until_open(&mut app, NETHER);
}

#[derive(Resource, Default)]
struct Answers(Vec<Result<DimensionOutcome, String>>);

fn server_with_a_full_deleted_folder() -> (App, PathBuf) {
    let save = scratch_world("orders");
    for folder in 0..500 {
        let regions = save.join(format!("deleted/1/{folder}/region"));
        std::fs::create_dir_all(regions).unwrap();
    }
    let mut app = running_server();
    app.insert_resource(WorldSource(save.clone()));
    app.insert_resource(WorldSave(save.clone()));
    keep_answers(&mut app);
    (app, save)
}

fn keep_answers(app: &mut App) {
    app.init_resource::<Answers>();
    app.add_observer(
        |answer: On<DimensionAnswer>, mut answers: ResMut<Answers>| {
            let result = answer.result.as_ref();
            answers.0.push(result.copied().map_err(ToString::to_string));
        },
    );
}

fn flat_with_an_unknown_block() -> DimensionTemplate {
    let layer: NbtCompound = [
        ("block".to_owned(), NbtTag::String("test:absent".into())),
        ("height".to_owned(), NbtTag::Int(1)),
    ]
    .into_iter()
    .collect();
    let settings: NbtCompound = [(
        "layers".to_owned(),
        NbtTag::List(vec![NbtTag::Compound(layer)]),
    )]
    .into_iter()
    .collect();
    DimensionTemplate {
        dimension_type: dimension_type_keys::THE_NETHER.into(),
        ..DimensionTemplate::from_generator(ChunkGenerator::Flat(FlatChunkGenerator {
            settings: NbtTag::Compound(settings),
        }))
    }
}

#[test]
fn the_orders_of_one_key_run_in_the_order_of_their_calls() {
    let create = |template| DimensionAction::Create(Box::new(template));
    let open_or_create = |template| DimensionAction::OpenOrCreate(Box::new(template));
    let nether = || flat_template(dimension_type_keys::THE_NETHER);
    let end = || flat_template(dimension_type_keys::THE_END);
    let in_memory = || DimensionTemplate {
        storage: DimensionStorage::Memory,
        ..nether()
    };
    let refused = |error: &str| Err(error.to_owned());
    let rows = [
        (
            "a create waits for the delete before it",
            vec![create(nether())],
            vec![DimensionAction::Delete, open_or_create(end())],
            vec![Ok(DimensionOutcome::Done), Ok(DimensionOutcome::Created)],
            "minecraft:the_end",
        ),
        (
            "a create does not fail with the failed create before it",
            vec![],
            vec![
                create(flat_with_an_unknown_block()),
                open_or_create(nether()),
            ],
            vec![
                refused(
                    "the generator minecraft:flat failed: a flat layer names test:absent, which is not a block key",
                ),
                Ok(DimensionOutcome::Created),
            ],
            "minecraft:the_nether",
        ),
        (
            "an open dimension keeps its storage",
            vec![create(in_memory())],
            vec![open_or_create(nether()), open_or_create(in_memory())],
            vec![
                refused(
                    "the storage of the dimension is the memory, and the template asks for the save of the world",
                ),
                Ok(DimensionOutcome::AlreadyOpen),
            ],
            "minecraft:the_nether",
        ),
        (
            "a create of a saved dimension changes nothing",
            vec![create(nether())],
            vec![DimensionAction::Close, create(end()), DimensionAction::Open],
            vec![
                Ok(DimensionOutcome::Done),
                refused("the dimension is saved"),
                Ok(DimensionOutcome::Loaded),
            ],
            "minecraft:the_nether",
        ),
    ];
    for (name, before, orders, answers, opened) in rows {
        let (mut app, save) = server_with_a_full_deleted_folder();
        for action in before {
            host_app::order_dimension(&mut app, "test:island", action);
        }
        tick_until_answered(&mut app);
        app.insert_resource(Answers::default());

        app.world_mut()
            .resource_mut::<NextState<AppState>>()
            .set(AppState::Playing);
        for action in orders {
            host_app::order_dimension(&mut app, "test:island", action);
        }
        tick_until_answered(&mut app);

        assert_eq!(app.world().resource::<Answers>().0, answers, "{name}");
        let running = app.world().resource::<RunningDimensions>();
        let island = running
            .find(&"test:island".parse().unwrap())
            .map(|island| island.dimension_type);
        assert_eq!(island, Some(dimension_type(opened)), "{name}");
        drop(app);
        std::fs::remove_dir_all(save).unwrap();
    }
}

#[test]
fn a_dimension_that_no_start_list_names_is_no_world_spawn() {
    let mut app = host_app::make_host_app();
    app.insert_resource(StartList::default());
    keep_answers(&mut app);
    host_app::materialise_sub_apps(&mut app, &[("minecraft:overworld", "minecraft:overworld")]);
    app.insert_resource(Answers::default());

    for action in [DimensionAction::Evict, DimensionAction::Close] {
        host_app::order_dimension(&mut app, "minecraft:overworld", action);
    }
    tick_until_answered(&mut app);
    assert_eq!(
        app.world().resource::<Answers>().0,
        [
            Err("the server has no world spawn for the players of the dimension".to_owned()),
            Ok(DimensionOutcome::Done),
        ]
    );
}

fn save_with_folders() -> PathBuf {
    let save = scratch_world("folders").canonicalize().unwrap();
    std::fs::write(save.join("level.dat"), []).unwrap();
    for folder in ["", "plot", "other"] {
        std::fs::create_dir_all(save.join(folder)).unwrap();
        std::fs::write(save.join(folder).join("session.lock"), []).unwrap();
    }
    save
}

#[test]
fn the_calls_for_named_folders_share_their_locks_and_the_earlier_call_wins() {
    const FIRST: &str = "test:first";
    const SECOND: &str = "test:second";
    let writes: fn(PathBuf) -> DimensionStorage = DimensionStorage::Folder;
    let reads: fn(PathBuf) -> DimensionStorage = DimensionStorage::ReadOnly;
    let rows = [
        (
            "two writers of one folder",
            [(FIRST, writes, "plot"), (SECOND, writes, "plot")],
            [None, None],
            &[FIRST] as &[&str],
        ),
        (
            "two readers of one folder",
            [(FIRST, reads, "plot"), (SECOND, reads, "plot")],
            [None, None],
            &[FIRST, SECOND],
        ),
        (
            "a reader, then a writer of one folder",
            [(FIRST, reads, "plot"), (SECOND, writes, "plot")],
            [None, None],
            &[FIRST],
        ),
        (
            "two writers in one save",
            [(FIRST, writes, "plot"), (SECOND, writes, "other")],
            [None, None],
            &[FIRST, SECOND],
        ),
        (
            "a writer, then a reader in one save",
            [(FIRST, writes, "plot"), (SECOND, reads, "other")],
            [None, None],
            &[FIRST],
        ),
        (
            "a writer after the close of a writer",
            [(FIRST, writes, "plot"), (SECOND, writes, "plot")],
            [None, Some(FIRST)],
            &[SECOND],
        ),
        (
            "a writer after the close of a reader",
            [(FIRST, reads, "plot"), (SECOND, writes, "plot")],
            [None, Some(FIRST)],
            &[SECOND],
        ),
        (
            "an earlier writer that waits for a close",
            [(FIRST, writes, "plot"), (SECOND, writes, "plot")],
            [Some(FIRST), None],
            &[FIRST],
        ),
    ];
    for (name, calls, closes, open) in rows {
        let save = save_with_folders();
        let mut app = running_server();
        keep_answers(&mut app);
        for ((key, storage, folder), closed) in calls.into_iter().zip(closes) {
            if let Some(closed) = closed {
                if closed == key {
                    ask_open(&mut app, key);
                }
                tick_until_answered(&mut app);
                host_app::order_dimension(&mut app, closed, DimensionAction::Close);
            }
            let template = DimensionTemplate {
                storage: storage(save.join(folder)),
                ..flat_template(dimension_type_keys::THE_NETHER)
            };
            let action = DimensionAction::Create(Box::new(template));
            host_app::order_dimension(&mut app, key, action);
        }
        tick_until_answered(&mut app);

        let visible = [&["minecraft:overworld"], open].concat();
        assert_eq!(Visible::now(&mut app), Visible::of(&visible), "{name}");
        for folder in ["", "plot", "other"] {
            let used = |(key, _, used): &(&str, _, &str)| open.contains(key) && *used == folder;
            assert_eq!(
                SaveLock::is_held(&save.join(folder)).unwrap(),
                folder.is_empty() || calls.iter().any(used),
                "{name}: {folder}"
            );
        }
        for answer in &app.world().resource::<Answers>().0 {
            if let Err(error) = answer {
                assert!(error.contains(save.to_str().unwrap()), "{name}: {error}");
            }
        }
        drop(app);
        std::fs::remove_dir_all(save).unwrap();
    }
}

#[test]
fn a_folder_in_a_save_that_another_holder_locks_stays_closed_and_unlocked() {
    let save = save_with_folders();
    let lock = SaveLock::take(&save).unwrap();
    for storage in [DimensionStorage::Folder, DimensionStorage::ReadOnly] {
        let mut app = running_server();
        keep_answers(&mut app);
        let template = DimensionTemplate {
            storage: storage(save.join("plot")),
            ..flat_template(dimension_type_keys::THE_NETHER)
        };
        let action = DimensionAction::Create(Box::new(template));
        host_app::order_dimension(&mut app, NETHER, action);
        tick_until_answered(&mut app);
        assert_eq!(
            Visible::now(&mut app),
            Visible::of(&["minecraft:overworld"])
        );
        assert!(!SaveLock::is_held(&save.join("plot")).unwrap());
        assert!(matches!(
            app.world().resource::<Answers>().0.as_slice(),
            [Err(error)] if error.contains(save.to_str().unwrap())
        ));
    }
    drop(lock);
    std::fs::remove_dir_all(save).unwrap();
}
