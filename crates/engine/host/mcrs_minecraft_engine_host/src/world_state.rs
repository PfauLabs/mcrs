use bevy_app::{App, First, FixedFirst, Plugin, Startup};
use bevy_ecs::message::MessageUpdateSystems;
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use mcrs_minecraft_engine_dimension::{GameRules, WorldSave, WorldSource};
use mcrs_minecraft_environment::{WorldClock, WorldClocks};
use mcrs_minecraft_game_rule_key::game_rule_keys::GameRule;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_save::{
    LevelDat, SaveError, WeatherData, WorldClockStates, read_birth_clock, read_game_rules,
    read_level_dat, read_weather, read_world_clocks, write_birth_clock, write_game_rules,
    write_level_dat, write_weather, write_world_clocks,
};
use std::path::PathBuf;
use tracing::error;

use mcrs_minecraft_core::{Difficulty, DifficultyEdit, WorldDifficulty};
use mcrs_minecraft_engine_bus::GameTime;
use mcrs_minecraft_engine_cells::{
    AUTOSAVE_INTERVAL, AutosavePlugin, advance_autosave_cadence, autosave_due,
};
use mcrs_minecraft_engine_dimensions::FirstStart;
use mcrs_minecraft_engine_tick::BirthClock;

use crate::birth_clock::advance_birth_clock;
use crate::world_open_error::{WorldOpenError, fail_start, world_opened};
use mcrs_minecraft_engine_shared::{BackgroundWriter, SavedSpawn, ServerEdit, Weather, WriteJob};

#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct StartDifficulty(pub Difficulty);

#[derive(Resource, Debug)]
pub struct OpenedLevel(pub LevelDat);

pub struct WorldStatePlugin;

impl Plugin for WorldStatePlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<AutosavePlugin>() {
            app.add_plugins(AutosavePlugin);
        }
        app.init_resource::<WorldStateWriter>();
        app.init_resource::<BirthClock>();
        app.add_systems(
            Startup,
            (
                load_world_state,
                load_birth_clock,
                reserve_birth_ticks.run_if(not(resource_exists::<FirstStart>)),
            )
                .chain()
                .run_if(world_opened),
        );
        app.add_systems(
            First,
            reserve_birth_ticks
                .run_if(resource_removed::<FirstStart>)
                .after(MessageUpdateSystems),
        );
        app.add_systems(
            FixedFirst,
            (
                reap_world_state.run_if(writer_busy),
                autosave_world_state
                    .after(advance_autosave_cadence)
                    .after(advance_birth_clock)
                    .run_if(autosave_due)
                    .run_if(not(resource_exists::<FirstStart>)),
            )
                .chain(),
        );
    }
}

pub(crate) fn load_world_state(
    mut commands: Commands,
    (source, save): (Option<Res<WorldSource>>, Option<Res<WorldSave>>),
    mut time: ResMut<GameTime>,
    mut weather: ResMut<Weather>,
    mut difficulty: ResMut<WorldDifficulty>,
    mut clocks: ResMut<WorldClocks>,
    registries: Option<Res<CurrentRegistries>>,
    opened: Option<Res<OpenedLevel>>,
    start: Option<Res<StartDifficulty>>,
) {
    let level = match (source.as_deref(), save.as_deref(), opened.as_deref()) {
        (Some(_), _, Some(OpenedLevel(level))) => Some(level),
        (Some(WorldSource(dir)), _, None) | (None, Some(WorldSave(dir)), _) => {
            fail_start(
                commands.reborrow(),
                WorldOpenError::LevelNotOpened { dir: dir.clone() },
            );
            return;
        }
        (None, None, _) => None,
    };
    let settings = level.map_or(*difficulty, |level| level.difficulty_settings);
    difficulty.set_if_neq(at_start(settings, start.as_deref()));
    let (Some(source), Some(level)) = (source, level) else {
        return;
    };
    time.set_if_neq(GameTime(level.time));
    commands.insert_resource(SavedSpawn(level.spawn.clone()));
    commands.remove_resource::<OpenedLevel>();
    if let Some(saved) = Loaded::read(read_weather(&source.0), "weather").present() {
        let loaded = Weather {
            clear_ticks: saved.clear_weather_time.max(0).cast_unsigned(),
            rain_ticks: saved.rain_time.max(0).cast_unsigned(),
            thunder_ticks: saved.thunder_time.max(0).cast_unsigned(),
            raining: saved.raining,
            thundering: saved.thundering,
            ..Weather::default()
        };
        weather.set_if_neq(Weather {
            level: loaded.initial_level(),
            ..loaded
        });
    }
    if let Some(saved) = Loaded::read(read_game_rules(&source.0), "game rules").present() {
        for (rule, value) in saved.iter() {
            commands.trigger(ServerEdit::GameRule { rule, value });
        }
    }
    if let Some(registries) = registries
        && let Some(registry) = registries.registry::<WorldClock>()
        && let Some(saved) = Loaded::read(read_world_clocks(&source.0), "world clocks").present()
    {
        for (id, name, _) in registry.iter() {
            if let Some(state) = saved.get(name) {
                clocks.insert(id, *state);
            }
        }
    }
}

fn load_birth_clock(
    source: Option<Res<WorldSource>>,
    time: Res<GameTime>,
    mut clock: ResMut<BirthClock>,
) {
    let Some(source) = source else {
        return;
    };
    let tick = Loaded::read(read_birth_clock(&source.0), "birth clock")
        .present()
        .unwrap_or_else(|| u64::try_from(time.0).unwrap_or_default());
    clock.set_if_neq(BirthClock(tick));
}

fn reserve_birth_ticks(
    save: Option<Res<WorldSave>>,
    clock: Res<BirthClock>,
    mut writer: ResMut<WorldStateWriter>,
) {
    if let Some(save) = save {
        writer.submit(WorldStateWrite {
            dir: save.0.clone(),
            birth_clock: Some(reserved(*clock)),
            ..WorldStateWrite::default()
        });
    }
}

fn reserved(BirthClock(tick): BirthClock) -> u64 {
    tick.saturating_add(u64::from(AUTOSAVE_INTERVAL))
}

fn at_start(settings: WorldDifficulty, start: Option<&StartDifficulty>) -> WorldDifficulty {
    start
        .and_then(|StartDifficulty(setting)| settings.apply(DifficultyEdit::Set(*setting)))
        .unwrap_or(settings)
}

enum Loaded<T> {
    Missing,
    Present(T),
    Unreadable,
}

impl<T> Loaded<T> {
    fn read(result: Result<T, SaveError>, name: &str) -> Self {
        match result {
            Ok(value) => Self::Present(value),
            Err(SaveError::Missing { .. }) => Self::Missing,
            Err(err) => {
                error!("{name} unreadable and left alone: {err}");
                Self::Unreadable
            }
        }
    }

    fn or_missing(self, missing: impl FnOnce() -> T) -> Option<T> {
        match self {
            Self::Present(value) => Some(value),
            Self::Missing => Some(missing()),
            Self::Unreadable => None,
        }
    }

    fn is_unreadable(&self) -> bool {
        matches!(self, Self::Unreadable)
    }

    fn present(self) -> Option<T> {
        match self {
            Self::Present(value) => Some(value),
            Self::Missing | Self::Unreadable => None,
        }
    }
}

#[derive(Default)]
pub struct WorldStateWrite {
    dir: PathBuf,
    time: Option<i64>,
    difficulty: Option<WorldDifficulty>,
    weather: Option<WeatherData>,
    rules: Option<mcrs_minecraft_save::GameRules>,
    clocks: Option<WorldClockStates>,
    birth_clock: Option<u64>,
}

impl WorldStateWrite {
    fn absorb(&mut self, newer: Self) {
        self.dir = newer.dir;
        self.time = newer.time.or(self.time);
        self.difficulty = newer.difficulty.or(self.difficulty);
        self.weather = newer.weather.or(self.weather.take());
        self.rules = newer.rules.or(self.rules.take());
        self.clocks = newer.clocks.or(self.clocks.take());
        self.birth_clock = newer.birth_clock.or(self.birth_clock);
    }

    fn write(self) -> bool {
        let dir = self.dir.as_path();
        let mut ok = true;
        if let Some(time) = self.time {
            ok &= Loaded::read(read_level_dat(dir), "level.dat")
                .or_missing(|| LevelDat {
                    level_name: "world".to_string(),
                    ..LevelDat::default()
                })
                .is_some_and(|mut level| {
                    level.time = time;
                    if let Some(settings) = self.difficulty {
                        level.difficulty_settings = settings;
                    }
                    saved("level.dat", write_level_dat(dir, &level))
                });
        }
        if let Some(weather) = &self.weather {
            ok &= !Loaded::read(read_weather(dir), "weather").is_unreadable()
                && saved("weather", write_weather(dir, weather));
        }
        if let Some(rules) = &self.rules {
            ok &= !Loaded::read(read_game_rules(dir), "game rules").is_unreadable()
                && saved("game rules", write_game_rules(dir, rules));
        }
        if let Some(clocks) = self.clocks {
            ok &= Loaded::read(read_world_clocks(dir), "world clocks")
                .or_missing(WorldClockStates::default)
                .is_some_and(|mut saved_clocks| {
                    saved_clocks.extend(clocks);
                    saved("world clocks", write_world_clocks(dir, &saved_clocks))
                });
        }
        if let Some(value) = self.birth_clock {
            ok &= !Loaded::read(read_birth_clock(dir), "birth clock").is_unreadable()
                && saved("birth clock", write_birth_clock(dir, value));
        }
        ok
    }
}

fn saved(name: &str, result: Result<(), SaveError>) -> bool {
    match result {
        Ok(()) => true,
        Err(err) => {
            error!("{name} not saved: {err}");
            false
        }
    }
}

#[derive(Resource, Default)]
pub struct WorldStateWriter {
    writer: BackgroundWriter<WorldStateWrite>,
    failed: bool,
}

impl WriteJob for WorldStateWrite {
    type Output = bool;

    fn merge(&mut self, newer: Self) {
        self.absorb(newer);
    }

    fn run(self) -> bool {
        self.write()
    }
}

impl WorldStateWriter {
    pub fn submit(&mut self, write: WorldStateWrite) {
        let failed = &mut self.failed;
        self.writer.submit(write, |ok| *failed = !ok);
    }

    pub fn reap(&mut self) {
        let failed = &mut self.failed;
        self.writer.reap(|ok| *failed = !ok);
    }

    #[must_use]
    pub fn is_idle(&self) -> bool {
        self.writer.is_idle()
    }

    #[must_use]
    pub fn failed(&self) -> bool {
        self.failed
    }
}

#[derive(SystemParam)]
pub struct WorldStateSources<'w> {
    save: Option<Res<'w, WorldSave>>,
    first_start: Option<Res<'w, FirstStart>>,
    time: Option<Res<'w, GameTime>>,
    difficulty: Option<Res<'w, WorldDifficulty>>,
    weather: Option<Res<'w, Weather>>,
    rules: Option<Res<'w, GameRules>>,
    clocks: Option<Res<'w, WorldClocks>>,
    registries: Option<Res<'w, CurrentRegistries>>,
    birth_clock: Option<Res<'w, BirthClock>>,
}

impl WorldStateSources<'_> {
    #[must_use]
    pub fn snapshot(&self) -> Option<WorldStateWrite> {
        let save = self.save.as_ref().filter(|_| self.first_start.is_none())?;
        let time = self.time.as_deref().copied().unwrap_or_default();
        let weather = self.weather.as_deref().map(|weather| WeatherData {
            clear_weather_time: weather.clear_ticks.cast_signed(),
            rain_time: weather.rain_ticks.cast_signed(),
            thunder_time: weather.thunder_ticks.cast_signed(),
            raining: weather.raining,
            thundering: weather.thundering,
        });
        let rules = self.rules.as_deref().map(|rules| {
            let mut saved = mcrs_minecraft_save::GameRules::default();
            for &rule in GameRule::ALL {
                saved.set(rule, rules.get(rule));
            }
            saved
        });
        let clocks = match (self.clocks.as_deref(), self.registries.as_deref()) {
            (Some(clocks), Some(registries)) => {
                registries.registry::<WorldClock>().map(|registry| {
                    registry
                        .iter()
                        .filter_map(|(id, name, _)| {
                            clocks.get(id).map(|state| (name.clone(), *state))
                        })
                        .collect()
                })
            }
            _ => None,
        };
        Some(WorldStateWrite {
            dir: save.0.clone(),
            time: Some(time.0),
            difficulty: self.difficulty.as_deref().copied(),
            weather,
            rules,
            clocks,
            birth_clock: self.birth_clock.as_deref().copied().map(reserved),
        })
    }
}

pub(crate) fn autosave_world_state(
    sources: WorldStateSources,
    mut writer: ResMut<WorldStateWriter>,
) {
    if let Some(write) = sources.snapshot() {
        writer.submit(write);
    }
}

fn writer_busy(writer: Res<WorldStateWriter>) -> bool {
    !writer.is_idle()
}

fn reap_world_state(mut writer: ResMut<WorldStateWriter>) {
    writer.reap();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::birth_clock::BirthClockPlugin;
    use crate::server_state_host_plugin::{ServerStateHostPlugin, apply_host_edit};
    use crate::world_open_error::{FailedStart, WorldLock};
    use bevy_app::AppExit;
    use bevy_ecs::system::RunSystemOnce;
    use mcrs_minecraft_engine_bus::OutboundPlayerPacket;
    use mcrs_minecraft_registry_fixtures::test_registries;
    use mcrs_minecraft_save::{SaveLock, write_game_rules, write_level_dat, write_weather};

    fn temp_dir(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("mcrs-world-state-{}-{name}", std::process::id()))
    }

    fn world(dir: &std::path::Path) -> World {
        let mut world = World::new();
        world.insert_resource(WorldSource(dir.to_path_buf()));
        world.insert_resource(WorldSave(dir.to_path_buf()));
        world.insert_resource(OpenedLevel(LevelDat::default()));
        world.init_resource::<GameTime>();
        world.init_resource::<Weather>();
        world.init_resource::<WorldDifficulty>();
        world.init_resource::<GameRules>();
        world.init_resource::<WorldClocks>();
        world.init_resource::<WorldStateWriter>();
        world.add_observer(apply_host_edit);
        world
    }

    #[test]
    fn the_host_state_loads_and_saves_every_game_rule_and_level_field() {
        let dir = temp_dir("round_trip");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let level = LevelDat {
            level_name: "kept".to_owned(),
            time: 42,
            last_played: 9,
            ..LevelDat::default()
        };
        write_level_dat(&dir, &level).unwrap();
        write_weather(
            &dir,
            &WeatherData {
                clear_weather_time: 90,
                rain_time: 20,
                thunder_time: 10,
                raining: true,
                thundering: false,
            },
        )
        .unwrap();
        let mut saved_rules = mcrs_minecraft_save::GameRules::default();
        saved_rules.set(GameRule::AdvanceTime, 0);
        saved_rules.set(GameRule::RandomTickSpeed, 7);
        write_game_rules(&dir, &saved_rules).unwrap();

        let mut world = world(&dir);
        world.insert_resource(OpenedLevel(level));
        world.run_system_once(load_world_state).unwrap();
        assert_eq!(world.resource::<GameTime>().0, 42);
        assert_eq!(world.resource::<Weather>().clear_ticks, 90);
        assert!(world.resource::<Weather>().raining);
        assert!(!world.resource::<GameRules>().is_on(GameRule::AdvanceTime));
        assert_eq!(
            world.resource::<GameRules>().get(GameRule::RandomTickSpeed),
            7
        );

        world.resource_mut::<GameTime>().set_if_neq(GameTime(77));
        world
            .resource_mut::<Weather>()
            .map_unchanged(|weather| &mut weather.raining)
            .set_if_neq(false);
        world.run_system_once(autosave_world_state).unwrap();
        let read = mcrs_minecraft_save::read_level_dat(&dir).unwrap();
        assert_eq!(read.time, 77);
        assert_eq!(read.level_name, "kept");
        assert_eq!(read.last_played, 9);
        assert!(!mcrs_minecraft_save::read_weather(&dir).unwrap().raining);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_difficulty_setting_replaces_the_saved_difficulty_and_keeps_the_lock() {
        let locked = |settings: WorldDifficulty| settings.apply(DifficultyEdit::Lock).unwrap();
        let peaceful = locked(WorldDifficulty::new(Difficulty::Peaceful));
        let cases = [
            ("integrated", peaceful, None, peaceful),
            (
                "dedicated",
                peaceful,
                Some(Difficulty::Easy),
                locked(WorldDifficulty::new(Difficulty::Easy)),
            ),
            (
                "hardcore",
                locked(WorldDifficulty::HARDCORE),
                Some(Difficulty::Easy),
                locked(WorldDifficulty::HARDCORE),
            ),
        ];
        for (name, saved, setting, expected) in cases {
            let dir = temp_dir(&format!("difficulty_{name}"));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let level = LevelDat {
                difficulty_settings: saved,
                ..LevelDat::default()
            };
            write_level_dat(&dir, &level).unwrap();

            let mut app = App::new();
            app.add_message::<OutboundPlayerPacket>();
            app.insert_resource(WorldSource(dir.clone()));
            app.insert_resource(WorldSave(dir.clone()));
            app.insert_resource(OpenedLevel(level));
            app.init_resource::<GameTime>();
            app.init_resource::<WorldClocks>();
            if let Some(setting) = setting {
                app.insert_resource(StartDifficulty(setting));
            }
            app.add_plugins((ServerStateHostPlugin, WorldStatePlugin));
            app.update();
            assert_eq!(
                *app.world().resource::<WorldDifficulty>(),
                expected,
                "{name}"
            );

            app.world_mut()
                .run_system_once(autosave_world_state)
                .unwrap();
            let read = mcrs_minecraft_save::read_level_dat(&dir).unwrap();
            assert_eq!(read.difficulty_settings, expected, "{name}: the save");
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    #[test]
    fn a_save_directory_without_an_opened_level_fails_the_start_and_keeps_the_file() {
        let dir = temp_dir("not_opened");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let level = LevelDat {
            time: 42,
            difficulty_settings: WorldDifficulty::HARDCORE
                .apply(DifficultyEdit::Lock)
                .unwrap(),
            ..LevelDat::default()
        };
        write_level_dat(&dir, &level).unwrap();
        let bytes = std::fs::read(dir.join("level.dat")).unwrap();

        let mut app = App::new();
        app.add_message::<OutboundPlayerPacket>();
        app.insert_resource(WorldSource(dir.clone()));
        app.insert_resource(WorldSave(dir.clone()));
        app.insert_resource(WorldLock(SaveLock::take(&dir).unwrap()));
        app.insert_resource(StartDifficulty(Difficulty::Hard));
        app.init_resource::<GameTime>();
        app.init_resource::<WorldClocks>();
        app.add_plugins((ServerStateHostPlugin, WorldStatePlugin, BirthClockPlugin));
        app.update();

        assert_eq!(app.should_exit(), Some(AppExit::error()));
        assert!(SaveLock::take(&dir).is_ok(), "the world lock is released");
        assert_eq!(
            *app.world().resource::<WorldDifficulty>(),
            WorldDifficulty::default(),
            "a failed start applies no difficulty setting"
        );
        assert!(
            !dir.join("data/mcrs/birth_clock.dat").exists(),
            "no file is written into a world that did not open"
        );
        assert!(matches!(
            &app.world().resource::<FailedStart>().0,
            WorldOpenError::LevelNotOpened { dir: failed } if *failed == dir
        ));
        app.world_mut()
            .run_system_once(autosave_world_state)
            .unwrap();
        assert_eq!(std::fs::read(dir.join("level.dat")).unwrap(), bytes);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_unreadable_host_state_file_is_left_alone_and_the_save_fails() {
        for (name, file, bytes) in [
            ("level", "level.dat", b"not a level".as_slice()),
            (
                "weather",
                "data/minecraft/weather.dat",
                b"not weather".as_slice(),
            ),
            (
                "rules",
                "data/minecraft/game_rules.dat",
                b"not rules".as_slice(),
            ),
        ] {
            let dir = temp_dir(&format!("unreadable_{name}"));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(dir.join("data/minecraft")).unwrap();
            let path = dir.join(file);
            std::fs::write(&path, bytes).unwrap();

            let mut world = world(&dir);
            world.run_system_once(autosave_world_state).unwrap();
            world.resource_mut::<WorldStateWriter>().reap();

            assert_eq!(std::fs::read(&path).unwrap(), bytes, "{name}");
            assert!(
                world.resource::<WorldStateWriter>().failed(),
                "{name}: a state that the save left out is a failed save"
            );
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    #[test]
    fn unreadable_game_rules_keep_the_defaults_and_stay_on_disk() {
        let dir = temp_dir("corrupt_game_rules");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data/minecraft")).unwrap();
        let path = dir.join("data/minecraft/game_rules.dat");
        std::fs::write(&path, b"not rules").unwrap();

        let mut world = world(&dir);
        let default_speed = GameRules::default().get(GameRule::RandomTickSpeed);
        world.run_system_once(load_world_state).unwrap();
        assert_eq!(
            world.resource::<GameRules>().get(GameRule::RandomTickSpeed),
            default_speed,
            "a corrupt game rules file must not change the rules of this run"
        );

        world.run_system_once(autosave_world_state).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"not rules");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn unreadable_world_clocks_stay_on_disk() {
        let dir = temp_dir("corrupt_world_clocks");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data/minecraft")).unwrap();
        let path = dir.join("data/minecraft/world_clocks.dat");
        std::fs::write(&path, b"not clocks").unwrap();

        let registries = test_registries();
        assert!(
            registries.registry::<WorldClock>().is_some(),
            "the test registries declare world clocks, so the load reads the file"
        );
        let mut world = world(&dir);
        world.insert_resource(CurrentRegistries::new(registries.clone()));
        world.run_system_once(load_world_state).unwrap();

        world.run_system_once(autosave_world_state).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"not clocks");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
