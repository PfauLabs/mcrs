use bevy_ecs::prelude::{Commands, ResMut};
use bevy_ecs::resource::Resource;
use bevy_ecs::system::Res;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use mcrs_minecraft_core::VERSION;
use mcrs_minecraft_dimension_key::registry_keys::Dimension;
use mcrs_minecraft_engine_dimension::{DimensionList, WorldSave};
use mcrs_minecraft_engine_dimensions::DimensionGenerators;
use mcrs_minecraft_engine_host::{OpenedLevel, WorldOpenError, fail_start};
use mcrs_minecraft_engine_shared::{DefaultGameMode, WorldHost};
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_random::WorldSeed;
use mcrs_minecraft_registries::{CurrentRegistries, Registries};
use mcrs_minecraft_resource::{ResourceKeyBuf, ResourceLocationBuf};
use mcrs_minecraft_save::{
    LevelDat, LevelVersion, RespawnData, SaveError, WorldGenSettings, read_level_dat,
    read_level_data_version, read_world_gen_settings, restore_level_dat_backup, write_level_dat,
    write_world_gen_settings,
};
use mcrs_minecraft_world_preset::dimension::{DimensionEntry, Dimensions, bake, bake_list};
use mcrs_minecraft_world_preset::world_preset::WorldPreset;

use tracing::info;

#[derive(Resource, Clone)]
pub(crate) struct PluginDimensions(pub Dimensions);

#[derive(Resource)]
pub(crate) struct WorldPresetName(pub String);

pub(crate) fn bake_dimensions(
    mut commands: Commands,
    registries: Res<CurrentRegistries>,
    save: Option<Res<WorldSave>>,
    given: Option<Res<PluginDimensions>>,
    preset: Res<WorldPresetName>,
    host: Option<Res<WorldHost>>,
    mut seed: ResMut<WorldSeed>,
    stated_mode: Option<Res<DefaultGameMode>>,
) {
    let baked = dimension_list(
        &registries,
        save.as_deref(),
        given.as_deref(),
        &preset.0,
        host.map(|host| host.id),
        &mut seed,
        stated_mode.as_deref().map(|mode| mode.0),
    );
    match baked {
        Ok(BakedWorld {
            source,
            list,
            level,
        }) => {
            info!(%source, dimensions = list.len(), "dimension list");
            if let Some(level) = level {
                if let Some(mode) = GameMode::from_id(level.game_type) {
                    commands.insert_resource(DefaultGameMode(mode));
                }
                commands.insert_resource(OpenedLevel(level));
            } else if stated_mode.is_none() {
                commands.init_resource::<DefaultGameMode>();
            }
            commands.insert_resource(DimensionList::new(
                list.iter()
                    .map(|(key, entry)| (key.clone(), entry.dimension_type)),
            ));
            commands.insert_resource(DimensionGenerators(
                list.into_iter().map(|(_, entry)| entry.generator).collect(),
            ));
        }
        Err(error) => fail_start(commands.reborrow(), error),
    }
}

struct BakedWorld {
    source: String,
    list: Vec<(ResourceKeyBuf<Dimension>, DimensionEntry)>,
    level: Option<LevelDat>,
}

fn dimension_list(
    registries: &Registries,
    save: Option<&WorldSave>,
    given: Option<&PluginDimensions>,
    preset: &str,
    host: Option<Uuid>,
    seed: &mut WorldSeed,
    stated_mode: Option<GameMode>,
) -> Result<BakedWorld, WorldOpenError> {
    let (saved, level) = match save {
        Some(save) => {
            let new_world = NewWorld {
                dimensions: given.map(|given| &given.0),
                preset,
                seed: seed.0.cast_signed(),
                stated_mode,
            };
            let opened = open_world(&save.0, registries, &new_world, host)?;
            seed.0 = opened.seed.cast_unsigned();
            (Some(opened.dimensions), Some(opened.level))
        }
        None => (None, None),
    };
    let (source, list) = if let Some(given) = given {
        ("plugin".to_owned(), bake_list(&given.0, registries))
    } else if let Some(saved) = saved {
        ("save".to_owned(), bake(&saved, registries))
    } else {
        (
            preset.to_owned(),
            bake(preset_dimensions(registries, preset)?, registries),
        )
    };
    let list = list.map_err(|error| WorldOpenError::Dimensions(error.to_string()))?;
    Ok(BakedWorld {
        source,
        list,
        level,
    })
}

fn preset_dimensions<'r>(
    registries: &'r Registries,
    preset: &str,
) -> Result<&'r Dimensions, WorldOpenError> {
    registries
        .registry::<WorldPreset>()
        .and_then(|presets| presets.get(presets.by_name(&ResourceLocationBuf::read(preset).ok()?)?))
        .map(|named| &named.dimensions)
        .ok_or_else(|| {
            WorldOpenError::Dimensions(format!(
                "{}: no world preset is named {preset}",
                mcrs_minecraft_world_preset::registry_keys::WORLD_PRESET
            ))
        })
}

struct NewWorld<'a> {
    dimensions: Option<&'a Dimensions>,
    preset: &'a str,
    seed: i64,
    stated_mode: Option<GameMode>,
}

struct OpenedWorld {
    seed: i64,
    dimensions: Dimensions,
    level: LevelDat,
}

fn open_world(
    dir: &Path,
    registries: &Registries,
    new_world: &NewWorld,
    host: Option<Uuid>,
) -> Result<OpenedWorld, WorldOpenError> {
    let level = match read_level_data_version(dir) {
        Ok(Some(found)) if found == VERSION.world_version => {
            restore_level_dat_backup(dir)?;
            Some(read_level_dat(dir)?)
        }
        Ok(found) => return Err(version_error(dir, found)),
        Err(SaveError::Missing { .. }) => None,
        Err(error) => return Err(error.into()),
    };
    let settings = match read_world_gen_settings(dir, registries) {
        Ok(settings) => settings,
        Err(SaveError::Missing { .. }) if level.is_none() => {
            let dimensions = match new_world.dimensions {
                Some(given) => given.clone(),
                None => preset_dimensions(registries, new_world.preset)?.clone(),
            };
            let settings = WorldGenSettings {
                seed: new_world.seed,
                dimensions,
                bonus_chest: false,
                generate_structures: true,
                legacy_custom_options: None,
            };
            write_world_gen_settings(dir, &settings, registries)?;
            settings
        }
        Err(error) => return Err(error.into()),
    };
    let mut level = if let Some(level) = level {
        level
    } else {
        let level = new_level(
            dir,
            new_world
                .stated_mode
                .unwrap_or(DefaultGameMode::default().0),
        );
        write_level_dat(dir, &level)?;
        level
    };
    let read = level.clone();
    if let Some(mode) = new_world.stated_mode {
        level.game_type = mode.id();
    }
    if !level.initialized {
        level.spawn = RespawnData::default();
        level.initialized = true;
    }
    level.singleplayer_uuid = host.or(level.singleplayer_uuid);
    if level != read {
        write_level_dat(dir, &level)?;
    }
    Ok(OpenedWorld {
        seed: settings.seed,
        dimensions: settings.dimensions,
        level,
    })
}

fn version_error(dir: &Path, found: Option<i32>) -> WorldOpenError {
    WorldOpenError::DataVersion {
        dir: dir.to_owned(),
        found,
        expected: VERSION.world_version,
    }
}

fn new_level(dir: &Path, game_mode: GameMode) -> LevelDat {
    let last_played = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|since| i64::try_from(since.as_millis()).ok())
        .unwrap_or_default();
    LevelDat {
        version: Some(LevelVersion {
            name: VERSION.name.to_owned(),
            id: VERSION.world_version,
            snapshot: !VERSION.stable,
            series: VERSION.series_id.to_owned(),
        }),
        level_name: dir
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default(),
        game_type: game_mode.id(),
        last_played,
        initialized: false,
        ..LevelDat::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
    use mcrs_minecraft_nbt_serde::nbt_compress::write_gzip_compound_tag_to_bytes;
    use mcrs_minecraft_registry_fixtures::test_registries;
    use std::path::PathBuf;

    fn open(dir: &Path) -> Result<OpenedWorld, WorldOpenError> {
        let new_world = NewWorld {
            dimensions: None,
            preset: "normal",
            seed: 42,
            stated_mode: None,
        };
        open_world(dir, test_registries(), &new_world, None)
    }

    fn created(dir: &Path) {
        open(dir).unwrap();
    }

    fn level_with_data(dir: &Path, data: NbtCompound) {
        let mut root = NbtCompound::new();
        root.put_component("Data", data);
        std::fs::write(
            dir.join("level.dat"),
            write_gzip_compound_tag_to_bytes(&root).unwrap(),
        )
        .unwrap();
    }

    fn another_data_version(dir: &Path) {
        created(dir);
        let mut data = NbtCompound::new();
        data.put_int("DataVersion", 1);
        level_with_data(dir, data);
    }

    fn no_data_version(dir: &Path) {
        created(dir);
        level_with_data(dir, NbtCompound::new());
    }

    fn a_damaged_level(dir: &Path) {
        created(dir);
        std::fs::write(dir.join("level.dat"), b"damaged").unwrap();
    }

    fn a_backup_of_another_data_version(dir: &Path) {
        created(dir);
        let mut data = NbtCompound::new();
        data.put_int("DataVersion", 1);
        data.put_int("KeyOfAnotherVersion", 1);
        level_with_data(dir, data);
        std::fs::rename(dir.join("level.dat"), dir.join("level.dat_old")).unwrap();
    }

    fn a_damaged_backup(dir: &Path) {
        std::fs::write(dir.join("level.dat_old"), b"damaged").unwrap();
    }

    fn a_level_and_no_seed(dir: &Path) {
        write_level_dat(dir, &LevelDat::default()).unwrap();
    }

    fn files(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
        let mut found = Vec::new();
        let mut pending = vec![dir.to_owned()];
        while let Some(next) = pending.pop() {
            for entry in std::fs::read_dir(next).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    pending.push(path);
                } else {
                    let bytes = std::fs::read(&path).unwrap();
                    found.push((path, bytes));
                }
            }
        }
        found.sort();
        found
    }

    #[test]
    fn a_world_that_does_not_read_is_refused_and_keeps_its_files() {
        let cases: [(&str, fn(&Path), fn(&WorldOpenError) -> bool); 6] = [
            (
                "another DataVersion",
                another_data_version,
                |error| matches!(error, WorldOpenError::DataVersion { found: Some(1), expected, .. } if *expected == VERSION.world_version),
            ),
            (
                "a level.dat_old of another DataVersion",
                a_backup_of_another_data_version,
                |error| matches!(error, WorldOpenError::DataVersion { found: Some(1), .. }),
            ),
            ("no DataVersion", no_data_version, |error| {
                matches!(error, WorldOpenError::DataVersion { found: None, .. })
            }),
            (
                "a damaged level.dat",
                a_damaged_level,
                |error| matches!(error, WorldOpenError::Save(SaveError::Nbt { path, .. }) if path.ends_with("level.dat")),
            ),
            (
                "a damaged level.dat_old",
                a_damaged_backup,
                |error| matches!(error, WorldOpenError::Save(SaveError::Nbt { path, .. }) if path.ends_with("level.dat_old")),
            ),
            (
                "a level.dat and no seed",
                a_level_and_no_seed,
                |error| matches!(error, WorldOpenError::Save(SaveError::Missing { path }) if path.ends_with("world_gen_settings.dat")),
            ),
        ];
        for (name, prepare, expected) in cases {
            let dir = std::env::temp_dir().join(format!("mcrs-refused-world-{}", Uuid::new_v4()));
            std::fs::create_dir_all(&dir).unwrap();
            prepare(&dir);
            let before = files(&dir);

            let error = open(&dir)
                .err()
                .unwrap_or_else(|| panic!("{name}: the world opens"));

            assert!(expected(&error), "{name}: {error:?}");
            assert!(
                error.to_string().contains(dir.to_str().unwrap()),
                "{name}: {error}"
            );
            assert_eq!(files(&dir), before, "{name}");
            std::fs::remove_dir_all(dir).unwrap();
        }
    }
}
