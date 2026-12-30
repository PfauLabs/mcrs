use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use bevy_app::{App, First};
use bevy_ecs::prelude::*;
use bevy_state::prelude::NextState;
use bevy_tasks::IoTaskPool;
use mcrs_minecraft_anvil::{StoredColumn, StoredSection};
use mcrs_minecraft_assets::AppState;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_chunk::{ChunkBlocks, VoxelPalette};
use mcrs_minecraft_chunk_key::chunk_status_keys::ChunkStatus;
use mcrs_minecraft_dimension_key::dimension_type_keys;
use mcrs_minecraft_dimension_key::registry_keys::Dimension;
use mcrs_minecraft_engine_cells::{ClosedDoor, DimCells, DimSubAppHandle};
use mcrs_minecraft_engine_columns::{GenerationAnswer, GenerationOutcome};
use mcrs_minecraft_engine_dimension::{RunningDimensions, WorldSave, WorldSource};
use mcrs_minecraft_engine_dimensions::{
    DimensionAction, DimensionAnswer, DimensionError, DimensionOutcome, DimensionStorage,
    DimensionTemplate, GeneratorFailure, GeneratorType, OpenAtStart, StartList, StoppedFiles,
};
use mcrs_minecraft_engine_generation::GeneratorAppExt;
use mcrs_minecraft_engine_server::{close_dimensions, open_dimensions, take_dim_outputs};
use mcrs_minecraft_engine_session::{Place, SessionPlacement};
use mcrs_minecraft_engine_world::WorldPlacement;
use mcrs_minecraft_heightmap::ColumnHeightmapSet;
use mcrs_minecraft_region_disk::RegionDisk;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_resource::{ResourceKeyBuf, ResourceLocation, rl};
use mcrs_minecraft_save::{
    Autosave, SaveLock, StartDimension, StartListChange, change_start_dimensions,
    read_start_dimensions,
};
use mcrs_minecraft_volume::ColumnLayout;
use mcrs_minecraft_world_preset::GeneratorSpawn;
use mcrs_minecraft_world_preset::chunk_generator::ChunkGenerator;
use mcrs_voxel::{BlockStateId, ColumnPos};

use crate::dimension::dimension_list::scratch_world;
use crate::host_app;
use crate::support::{dimension_type, flat_template};

const NETHER: &str = "minecraft:the_nether";
const DEBUG: ResourceLocation<'static> = rl!("minecraft:debug");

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
    let save = save_with_folders();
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

    keep_stop_answers(&mut app);
    let create = DimensionAction::Create(Box::new(plot_template(&save)));
    host_app::order_dimension(&mut app, "test:plot", create);
    let started = Instant::now();
    while !SaveLock::is_held(&save.join("plot")).unwrap() {
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "the opening locks no folder"
        );
        tick(&mut app);
    }
    stop(&mut app);
    assert_eq!(
        app.world().resource::<StopAnswers>().0,
        [Err(Some(StoppedFiles::Unchanged))]
    );
    let started = Instant::now();
    while SaveLock::is_held(&save.join("plot")).unwrap() {
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "the folder of the cancelled opening stays locked"
        );
        tick(&mut app);
    }
    drop(app);
    std::fs::remove_dir_all(save).unwrap();
}

fn stop(app: &mut App) {
    app.world_mut()
        .resource_mut::<DimCells>()
        .request_last_save();
    between_ticks(app);
}

#[cfg(unix)]
struct BlockedStartList {
    path: PathBuf,
    content: Vec<u8>,
}

#[cfg(unix)]
impl BlockedStartList {
    fn new(save: &Path) -> Self {
        let path = save.join("data/mcrs/start_dimensions.dat");
        let content = std::fs::read(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        let pipe = std::process::Command::new("mkfifo")
            .arg(&path)
            .status()
            .unwrap();
        assert!(pipe.success());
        Self { path, content }
    }

    fn pass_one_read(&self) {
        std::fs::write(&self.path, &self.content).unwrap();
    }

    fn pass_one_read_when_the_main_thread_waits(self) {
        IoTaskPool::get()
            .spawn_local(async move { self.pass_one_read() })
            .detach();
    }
}

#[cfg(unix)]
fn server_that_starts_another_dimension(test: &str) -> (App, PathBuf) {
    let save = scratch_world(test);
    let mut app = running_server();
    app.insert_resource(WorldSource(save.clone()));
    app.insert_resource(WorldSave(save.clone()));
    let entry = StartListChange::Put(StartDimension::default());
    change_start_dimensions(&save, "test:earlier".parse().unwrap(), entry).unwrap();
    (app, save)
}

#[cfg(unix)]
fn started_dimensions(save: &Path) -> Vec<(String, Autosave)> {
    let path = save.join("data/mcrs/start_dimensions.dat");
    assert!(
        std::fs::metadata(path).unwrap().is_file(),
        "the start list is not written"
    );
    let list = read_start_dimensions(save).unwrap();
    list.into_iter()
        .map(|(key, start)| (key.as_str().to_owned(), start.autosave))
        .collect()
}

#[cfg(unix)]
#[test]
fn a_stop_waits_for_the_first_files_of_an_opening_and_its_answer_names_them() {
    let (mut app, save) = server_that_starts_another_dimension("stopped_writes");
    keep_stop_answers(&mut app);
    let start_list = BlockedStartList::new(&save);

    host_app::order_dimension(&mut app, "test:island", create_started_island());
    let recipe = save.join("dimensions/test/island/data/mcrs/dimension.dat");
    let started = Instant::now();
    while !recipe.exists() {
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "the opening wrote no recipe"
        );
        tick(&mut app);
    }
    start_list.pass_one_read_when_the_main_thread_waits();
    stop(&mut app);

    assert_eq!(
        app.world().resource::<StopAnswers>().0,
        [Err(Some(StoppedFiles::Written))]
    );
    assert_eq!(
        started_dimensions(&save),
        [
            ("test:earlier".to_owned(), Autosave::On),
            ("test:island".to_owned(), Autosave::On)
        ]
    );
    drop(app);
    std::fs::remove_dir_all(save).unwrap();
}

#[cfg(unix)]
#[test]
fn a_stop_waits_for_the_order_that_writes_and_the_order_behind_it_changes_nothing() {
    let rows = [
        (
            "a change of the start list",
            DimensionAction::SetOpenAtStart(OpenAtStart::No),
            Ok(DimensionOutcome::Done),
            None,
        ),
        (
            "a change of the autosave",
            DimensionAction::SetAutosave(Autosave::Off),
            Ok(DimensionOutcome::Done),
            Some(Autosave::Off),
        ),
        (
            "a delete that leaves the start list",
            DimensionAction::Delete,
            Err(Some(StoppedFiles::Unchanged)),
            None,
        ),
    ];
    for (name, action, answer, island) in rows {
        let (mut app, save) = server_that_starts_another_dimension("stopped_orders");
        host_app::order_dimension(&mut app, "test:island", create_started_island());
        tick_until_answered(&mut app);
        keep_stop_answers(&mut app);
        let label = host_app::label_of(&app, "test:island");
        let start_list = BlockedStartList::new(&save);

        let deletes = matches!(action, DimensionAction::Delete);
        host_app::order_dimension(&mut app, "test:island", action);
        let behind = DimensionAction::SetOpenAtStart(OpenAtStart::Yes);
        host_app::order_dimension(&mut app, "test:island", behind);
        tick(&mut app);
        if deletes {
            start_list.pass_one_read();
            let started = Instant::now();
            while app.world().get::<ClosedDoor>(label).is_none() {
                assert!(
                    started.elapsed() < Duration::from_secs(30),
                    "the delete does not close its dimension"
                );
                tick(&mut app);
            }
        }
        start_list.pass_one_read_when_the_main_thread_waits();
        stop(&mut app);

        assert_eq!(
            app.world().resource::<StopAnswers>().0,
            [answer, Err(Some(StoppedFiles::Unchanged))],
            "{name}"
        );
        let mut listed = vec![("test:earlier".to_owned(), Autosave::On)];
        listed.extend(island.map(|autosave| ("test:island".to_owned(), autosave)));
        assert_eq!(started_dimensions(&save), listed, "{name}");
        assert!(
            save.join("dimensions/test/island/data/mcrs/dimension.dat")
                .is_file(),
            "{name}"
        );
        drop(app);
        std::fs::remove_dir_all(save).unwrap();
    }
}

#[cfg(unix)]
fn create_started_island() -> DimensionAction {
    DimensionAction::Create(Box::new(DimensionTemplate {
        open_at_start: OpenAtStart::Yes,
        ..flat_template(dimension_type_keys::THE_NETHER)
    }))
}

#[derive(Resource, Default)]
struct StopAnswers(Vec<Result<DimensionOutcome, Option<StoppedFiles>>>);

fn keep_stop_answers(app: &mut App) {
    app.init_resource::<StopAnswers>();
    app.add_observer(
        |answer: On<DimensionAnswer>, mut answers: ResMut<StopAnswers>| {
            let result = answer.result.as_ref();
            answers.0.push(result.copied().map_err(|error| match error {
                DimensionError::ServerStops(files) => Some(*files),
                _ => None,
            }));
        },
    );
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

fn refuse_plans_of_the_debug_generator(app: &mut App) {
    app.add_generator_type(GeneratorType {
        id: DEBUG,
        read: |generator| Ok(generator.clone()),
        plan: |_, _, _| Err(GeneratorFailure::new(DEBUG, "it has no plan")),
        spawn: |_, _| GeneratorSpawn::default(),
        sea_level: |_, _| 63,
        attach: |_, _, _| {},
    });
}

fn debug_template() -> DimensionTemplate {
    DimensionTemplate {
        dimension_type: dimension_type_keys::THE_NETHER.into(),
        ..DimensionTemplate::from_generator(ChunkGenerator::Debug)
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
            vec![create(debug_template()), open_or_create(nether())],
            vec![
                refused("the generator minecraft:debug failed: it has no plan"),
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
        refuse_plans_of_the_debug_generator(&mut app);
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
    ];
    for (name, calls, closes, open) in rows {
        let save = save_with_folders();
        let mut app = running_server();
        keep_answers(&mut app);
        for ((key, storage, folder), closed) in calls.into_iter().zip(closes) {
            if let Some(closed) = closed {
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

fn plot_template(save: &Path) -> DimensionTemplate {
    DimensionTemplate {
        storage: DimensionStorage::Folder(save.join("plot")),
        ..flat_template(dimension_type_keys::THE_NETHER)
    }
}

#[test]
fn a_call_that_waits_behind_its_own_key_leaves_the_folders_to_later_calls() {
    const BLOCKED: &str = "test:blocked";
    let save = save_with_folders();
    let mut app = running_server();
    keep_answers(&mut app);
    ask_open(&mut app, BLOCKED);
    tick_until_answered(&mut app);
    let label = host_app::label_of(&app, BLOCKED);
    let visitor = app
        .world_mut()
        .spawn(SessionPlacement::new(Place::InDim(label)))
        .id();

    host_app::order_dimension(&mut app, BLOCKED, DimensionAction::Evict);
    host_app::order_dimension(&mut app, BLOCKED, DimensionAction::Open);
    let create = DimensionAction::Create(Box::new(plot_template(&save)));
    host_app::order_dimension(&mut app, "test:plot", create);
    tick_until_open(&mut app, "test:plot");
    assert!(
        !host_app::orders_are_answered(&mut app),
        "the visitor holds the calls of its dimension"
    );

    app.world_mut().despawn(visitor);
    tick_until_answered(&mut app);
    drop(app);
    std::fs::remove_dir_all(save).unwrap();
}

#[test]
fn an_opening_waits_for_the_columns_that_the_earlier_close_of_its_folder_writes() {
    const FIRST: &str = "test:first";
    const SECOND: &str = "test:second";
    let save = save_with_folders();
    let layout = ColumnLayout::new(0, 1).unwrap();
    let mut app = running_server();
    keep_answers(&mut app);
    let create = || DimensionAction::Create(Box::new(plot_template(&save)));
    host_app::order_dimension(&mut app, FIRST, create());
    tick_until_answered(&mut app);

    let label = host_app::label_of(&app, FIRST);
    let mut written = StoredColumn::new(ChunkStatus::Full, 0, ColumnHeightmapSet::new(layout));
    written.inhabited_time = 7;
    written.sections = vec![StoredSection::new(
        ChunkBlocks::new(VoxelPalette::homogeneous(BlockStateId::AIR)),
        VoxelPalette::homogeneous(0),
        None,
        None,
    )];
    let columns = || (0..32).flat_map(|x| (0..32).map(move |z| ColumnPos::new(x, z)));
    let mut cells = app.world_mut().resource_mut::<DimCells>();
    for column in columns() {
        cells.put_generated(
            label,
            GenerationAnswer {
                column,
                outcome: GenerationOutcome::Generated(Box::new(written.clone())),
            },
        );
    }
    host_app::order_dimension(&mut app, FIRST, DimensionAction::Close);
    host_app::order_dimension(&mut app, SECOND, create());
    tick_until_open(&mut app, SECOND);

    assert!(
        app.world().resource::<DimCells>().save_complete(),
        "the opening passed the flush of the close"
    );
    let mut disk = RegionDisk::new(
        save.join("plot/region"),
        layout,
        app.world().resource::<Blocks>().clone(),
        (**app.world().resource::<CurrentRegistries>()).clone(),
    );
    for column in columns() {
        let read = disk.read_column(column).unwrap().chunk();
        assert_eq!(
            read.map(|read| read.chunk.inhabited_time),
            Some(7),
            "{column:?}"
        );
    }
    drop(app);
    std::fs::remove_dir_all(save).unwrap();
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
