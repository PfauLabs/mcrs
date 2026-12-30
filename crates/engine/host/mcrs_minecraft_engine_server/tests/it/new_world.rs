use crate::empty_noise::empty_noise;
use bevy_app::{App, AppExit};
use bevy_state::state::State;
use mcrs_minecraft_assets::AppState;
use mcrs_minecraft_core::{Difficulty, WorldDifficulty};
use mcrs_minecraft_engine_channel::ShutdownRequest;
use mcrs_minecraft_engine_dimensions::{FirstStart, StartList};
use mcrs_minecraft_engine_host::{FailedStart, WorldLock, WorldOpenError, WorldStateWriter};
use mcrs_minecraft_engine_login::ShutdownPlugin;
use mcrs_minecraft_engine_server::{
    DataPack, DimensionWorldsPlugin, ServerCorePlugin, WorldFolder, runner,
};
use mcrs_minecraft_engine_shared::{DefaultGameMode, SavedSpawn, WorldHost};
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_random::WorldSeed;
use mcrs_minecraft_registry_fixtures::test_registries;
use mcrs_minecraft_save::{
    LevelDat, RespawnData, SaveError, SaveLock, WorldGenSettings, read_level_dat, write_level_dat,
    write_world_gen_settings,
};
use mcrs_minecraft_world_preset::dimension::DimensionEntries;
use mcrs_minecraft_world_preset::world_preset::WorldPreset;
use std::path::Path;
use std::time::{Duration, Instant};

fn started(worlds: DimensionWorldsPlugin) -> App {
    started_in(App::new(), worlds)
}

fn started_in(app: App, worlds: DimensionWorldsPlugin) -> App {
    let mut app = assembled_in(app, worlds);
    run_until(&mut app, |app| {
        let written = !app.world().contains_resource::<FirstStart>()
            && app.world().resource::<WorldStateWriter>().is_idle();
        app.should_exit().is_some() || plays(app) && written
    });
    app
}

fn plays(app: &App) -> bool {
    *app.world().resource::<State<AppState>>().get() == AppState::Playing
}

fn assembled_in(mut app: App, worlds: DimensionWorldsPlugin) -> App {
    app.insert_resource(empty_noise());
    app.add_plugins((
        ServerCorePlugin {
            owns_task_pools: false,
            asset_path: Some(
                std::fs::canonicalize("../../../..")
                    .unwrap()
                    .join("assets")
                    .display()
                    .to_string(),
            ),
            data_pack: DataPack::Pack(
                mcrs_minecraft_client_jar::installed_vanilla()
                    .expect("the vanilla data pack is installed")
                    .clone(),
            ),
            ..Default::default()
        },
        worlds,
    ));
    app.finish();
    app.cleanup();
    app
}

fn run_until(app: &mut App, done: impl Fn(&App) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(45);
    while !done(app) {
        assert!(Instant::now() < deadline, "the server did not get there");
        app.update();
        runner::between_ticks(app);
    }
}

fn file_names(dir: &Path) -> Vec<String> {
    std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect()
}

fn dimension_keys(app: &App) -> Vec<String> {
    app.world()
        .resource::<StartList>()
        .iter()
        .map(|row| row.key.as_str().to_owned())
        .collect()
}

fn scratch(tag: &str) -> std::path::PathBuf {
    std::env::temp_dir()
        .join(format!("mcrs-new-world-{tag}-{}", Uuid::new_v4()))
        .join("My World")
}

fn written_by_a_creator(dir: &Path) {
    let level = LevelDat {
        level_name: "Named by the player".to_owned(),
        game_type: 1,
        allow_commands: true,
        difficulty_settings: WorldDifficulty::new(Difficulty::Hard),
        initialized: false,
        ..LevelDat::default()
    };
    write_level_dat(dir, &level).unwrap();
    write_world_gen_settings(
        dir,
        &WorldGenSettings {
            seed: 42,
            dimensions: preset_dimensions(),
            bonus_chest: false,
            generate_structures: true,
            legacy_custom_options: None,
        },
        test_registries(),
    )
    .unwrap();
}

fn preset_dimensions() -> DimensionEntries {
    test_registries()
        .registry::<WorldPreset>()
        .and_then(|presets| {
            presets.get(presets.by_name(
                &mcrs_minecraft_resource::ResourceLocationBuf::read("minecraft:normal").ok()?,
            )?)
        })
        .unwrap()
        .dimensions
        .clone()
}

fn fallback_spawn() -> RespawnData {
    RespawnData {
        pos: [8, 64, 8],
        ..RespawnData::default()
    }
}

fn empty(_: &Path) {}

fn only_the_backup(dir: &Path) {
    written_by_a_creator(dir);
    std::fs::rename(dir.join("level.dat"), dir.join("level.dat_old")).unwrap();
}

#[derive(Clone, Copy)]
struct Expected {
    level_name: &'static str,
    game_type: i32,
    game_mode: GameMode,
    allow_commands: bool,
    difficulty: Difficulty,
}

#[test]
fn a_world_opens_again_with_its_seed_and_its_settings() {
    let creator = Expected {
        level_name: "Named by the player",
        game_type: 1,
        game_mode: GameMode::Creative,
        allow_commands: true,
        difficulty: Difficulty::Hard,
    };
    let cases: [(&str, fn(&Path), Option<GameMode>, Expected); 3] = [
        (
            "a folder with only level.dat_old",
            only_the_backup,
            None,
            creator,
        ),
        (
            "a save with another mode than the stated one",
            written_by_a_creator,
            Some(GameMode::Adventure),
            Expected {
                game_type: 2,
                game_mode: GameMode::Adventure,
                ..creator
            },
        ),
        (
            "an empty folder",
            empty,
            Some(GameMode::Survival),
            Expected {
                level_name: "My World",
                game_type: 0,
                game_mode: GameMode::Survival,
                allow_commands: false,
                difficulty: Difficulty::Normal,
            },
        ),
    ];
    for (name, prepare, default_game_mode, expected) in cases {
        let dir = scratch("created");
        std::fs::create_dir_all(&dir).unwrap();
        prepare(&dir);
        let host = Uuid::from_u128(7);
        let first = started(DimensionWorldsPlugin {
            world: Some(WorldFolder::Save(dir.clone())),
            seed: 42,
            default_game_mode,
            host: Some(WorldHost {
                id: host,
                name: "Host".to_owned(),
            }),
            ..Default::default()
        });
        assert_eq!(first.should_exit(), None, "{name}");
        assert_eq!(
            first.world().resource::<WorldDifficulty>().difficulty(),
            expected.difficulty,
            "{name}"
        );
        assert_eq!(
            first.world().resource::<DefaultGameMode>().0,
            expected.game_mode,
            "{name}"
        );
        let dimensions = dimension_keys(&first);
        drop(first);

        let second = started(DimensionWorldsPlugin {
            world: Some(WorldFolder::Save(dir.clone())),
            seed: 9,
            ..Default::default()
        });
        assert_eq!(second.should_exit(), None, "{name}");
        assert_eq!(second.world().resource::<WorldSeed>().0, 42, "{name}");
        assert_eq!(
            second.world().resource::<WorldDifficulty>().difficulty(),
            expected.difficulty,
            "{name}"
        );
        assert_eq!(dimension_keys(&second), dimensions, "{name}");
        assert_eq!(
            second.world().resource::<DefaultGameMode>().0,
            expected.game_mode,
            "{name}"
        );
        let level = read_level_dat(&dir).unwrap();
        assert_eq!(level.level_name, expected.level_name, "{name}");
        assert_eq!(level.game_type, expected.game_type, "{name}");
        assert_eq!(level.allow_commands, expected.allow_commands, "{name}");
        assert_eq!(
            level.difficulty_settings.difficulty(),
            expected.difficulty,
            "{name}"
        );
        assert!(level.initialized, "{name}");
        assert_eq!(level.spawn, fallback_spawn(), "{name}");
        assert_eq!(level.singleplayer_uuid, Some(host), "{name}");
        assert!(!dir.join("level.dat_old").exists(), "{name}");
        std::fs::remove_dir_all(dir.parent().unwrap()).unwrap();
    }
}

#[test]
fn a_first_start_on_a_read_only_world_chooses_a_spawn_for_this_run() {
    let dir = scratch("read-only");
    std::fs::create_dir_all(&dir).unwrap();
    written_by_a_creator(&dir);
    let level = std::fs::read(dir.join("level.dat")).unwrap();
    let app = started(DimensionWorldsPlugin {
        world: Some(WorldFolder::ReadOnly(dir.clone())),
        ..Default::default()
    });
    assert_eq!(app.should_exit(), None);
    assert_eq!(app.world().resource::<SavedSpawn>().0, fallback_spawn());
    drop(app);
    assert_eq!(std::fs::read(dir.join("level.dat")).unwrap(), level);
    std::fs::remove_dir_all(dir.parent().unwrap()).unwrap();
}

#[test]
fn a_stop_before_the_first_files_leaves_a_folder_that_starts() {
    let dir = scratch("stopped");
    let worlds = || DimensionWorldsPlugin {
        world: Some(WorldFolder::Save(dir.clone())),
        ..Default::default()
    };
    let mut host = App::new();
    host.add_plugins(ShutdownPlugin);
    let mut stopped = assembled_in(host, worlds());
    run_until(&mut stopped, plays);
    assert!(stopped.world().contains_resource::<FirstStart>());
    stopped.world_mut().write_message(ShutdownRequest);
    run_until(&mut stopped, |app| app.should_exit().is_some());
    assert_eq!(stopped.should_exit(), Some(AppExit::Success));
    drop(stopped);
    assert_eq!(file_names(&dir), ["session.lock"]);

    let next = started(worlds());
    assert_eq!(next.should_exit(), None);
    assert!(dir.join("level.dat").exists());
    drop(next);
    std::fs::remove_dir_all(dir.parent().unwrap()).unwrap();
}

#[test]
fn a_world_that_does_not_read_does_not_start_and_keeps_its_files() {
    let dir = scratch("refused");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("level.dat_old"), b"damaged").unwrap();

    let app = started(DimensionWorldsPlugin {
        world: Some(WorldFolder::Save(dir.clone())),
        ..Default::default()
    });

    assert_eq!(app.should_exit(), Some(AppExit::error()));
    let error = &app.world().resource::<FailedStart>().0;
    assert!(
        matches!(error, WorldOpenError::Save(SaveError::Nbt { path, .. }) if path.ends_with("level.dat_old")),
        "{error:?}"
    );
    assert!(error.to_string().contains(dir.to_str().unwrap()), "{error}");
    let mut left = file_names(&dir);
    left.sort();
    assert_eq!(left, ["level.dat_old", "session.lock"]);
    assert_eq!(
        std::fs::read(dir.join("level.dat_old")).unwrap(),
        b"damaged"
    );
    assert!(!SaveLock::is_held(&dir).unwrap());
    drop(app);
    std::fs::remove_dir_all(dir.parent().unwrap()).unwrap();
}

#[test]
fn a_held_world_does_not_start_unless_its_lock_is_handed_in() {
    let dir = scratch("held");
    let lock = SaveLock::take(&dir).unwrap();
    let plugin = || DimensionWorldsPlugin {
        world: Some(WorldFolder::Save(dir.clone())),
        ..Default::default()
    };

    let refused = started(plugin());
    assert_eq!(refused.should_exit(), Some(AppExit::error()));
    assert!(matches!(
        refused.world().resource::<FailedStart>().0,
        WorldOpenError::Locked { .. }
    ));
    assert!(!dir.join("level.dat").exists());
    drop(refused);

    let mut host = App::new();
    host.insert_resource(WorldLock(lock));
    let opened = started_in(host, plugin());
    assert_eq!(opened.should_exit(), None);
    assert!(dir.join("level.dat").exists());
    assert!(SaveLock::is_held(&dir).unwrap());
    drop(opened);
    assert!(!SaveLock::is_held(&dir).unwrap());
    std::fs::remove_dir_all(dir.parent().unwrap()).unwrap();
}
