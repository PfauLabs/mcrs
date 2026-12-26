use bevy_ecs::prelude::{Commands, ResMut};
use bevy_ecs::resource::Resource;
use bevy_ecs::system::Res;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use mcrs_minecraft_core::VERSION;
use mcrs_minecraft_dimension_key::registry_keys::Dimension;
use mcrs_minecraft_engine_dimension::{DimensionList, WorldSave, WorldSource};
use mcrs_minecraft_engine_dimensions::DimensionGenerators;
use mcrs_minecraft_engine_host::{OpenedLevel, WorldOpenError, fail_start};
use mcrs_minecraft_engine_shared::{DefaultGameMode, WorldHost};
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_random::WorldSeed;
use mcrs_minecraft_registries::{CurrentRegistries, Registries};
use mcrs_minecraft_resource::{ResourceKeyBuf, ResourceLocationBuf};
use mcrs_minecraft_save::{
    LevelDat, LevelVersion, RespawnData, SaveError, WorldGenSettings, read_level_dat_or_backup,
    read_level_data_version, read_world_gen_settings, restore_level_dat_backup, write_level_dat,
    write_world_gen_settings,
};
use mcrs_minecraft_world_preset::dimension::{
    DimensionEntries, DimensionEntry, StructureGeneration, bake, bake_list,
};
use mcrs_minecraft_world_preset::world_preset::WorldPreset;

use tracing::info;

#[derive(Resource, Clone)]
pub(crate) struct PluginDimensions(pub DimensionEntries);

#[derive(Resource)]
pub(crate) struct StartGameMode(pub GameMode);

#[derive(Resource)]
pub(crate) struct WorldPresetName(pub String);

#[derive(Resource)]
pub(crate) struct PluginStructures(pub StructureGeneration);

pub(crate) fn bake_dimensions(
    mut commands: Commands,
    registries: Res<CurrentRegistries>,
    (source, save): (Option<Res<WorldSource>>, Option<Res<WorldSave>>),
    given: Option<Res<PluginDimensions>>,
    (preset, plugin_structures): (Res<WorldPresetName>, Res<PluginStructures>),
    host: Option<Res<WorldHost>>,
    mut seed: ResMut<WorldSeed>,
    stated_mode: Option<Res<StartGameMode>>,
) {
    let stated_mode = stated_mode.map(|mode| mode.0);
    let new_world = NewWorld {
        dimensions: given.as_deref().map(|given| &given.0),
        preset: &preset.0,
        seed: seed.0.cast_signed(),
        structures: plugin_structures.0,
    };
    let baked = dimension_list(
        &registries,
        source.as_deref(),
        save.as_deref(),
        &new_world,
        host.map(|host| host.id),
        &mut seed,
        stated_mode,
    );
    match baked {
        Ok(BakedWorld {
            source,
            list,
            structures,
            level,
        }) => {
            info!(%source, dimensions = list.len(), ?structures, "dimension list");
            commands.insert_resource(structures);
            commands.insert_resource(
                level
                    .as_ref()
                    .and_then(|level| GameMode::from_id(level.game_type))
                    .or(stated_mode)
                    .map(DefaultGameMode)
                    .unwrap_or_default(),
            );
            if let Some(level) = level {
                commands.insert_resource(OpenedLevel(level));
            }
            commands.insert_resource(DimensionList::new(
                list.iter()
                    .map(|(key, entry)| (key.clone(), entry.dimension_type)),
            ));
            commands.insert_resource(DimensionGenerators(
                list.into_iter().map(|(_, entry)| entry).collect(),
            ));
        }
        Err(error) => fail_start(commands.reborrow(), error),
    }
}

struct BakedWorld {
    source: String,
    list: Vec<(ResourceKeyBuf<Dimension>, DimensionEntry)>,
    structures: StructureGeneration,
    level: Option<LevelDat>,
}

fn dimension_list(
    registries: &Registries,
    source: Option<&WorldSource>,
    save: Option<&WorldSave>,
    new_world: &NewWorld,
    host: Option<Uuid>,
    seed: &mut WorldSeed,
    stated_mode: Option<GameMode>,
) -> Result<BakedWorld, WorldOpenError> {
    if let (Some(WorldSource(read)), Some(WorldSave(written))) = (source, save)
        && read != written
    {
        return Err(WorldOpenError::TwoFolders {
            read: read.clone(),
            written: written.clone(),
        });
    }
    let opened = source
        .map(|source| {
            open_world(
                source,
                save.is_some(),
                registries,
                new_world,
                host,
                stated_mode,
            )
        })
        .transpose()?;
    let structures = opened
        .as_ref()
        .map_or(new_world.structures, OpenedWorld::structures);
    let preset = new_world.preset;
    let (source, list) = if let Some(given) = new_world.dimensions {
        ("plugin".to_owned(), bake_list(given, registries))
    } else if let Some(opened) = &opened {
        (
            "save".to_owned(),
            bake(&opened.settings.dimensions, registries),
        )
    } else {
        (
            preset.to_owned(),
            bake(preset_dimensions(registries, preset)?, registries),
        )
    };
    let mut list = list.map_err(|error| WorldOpenError::Dimensions(error.to_string()))?;
    if structures == StructureGeneration::Off {
        for (_, entry) in &mut list {
            entry.structures = StructureGeneration::Off;
        }
    }
    if let Some(opened) = &opened {
        if let Some(save) = save {
            persist_world(save, registries, opened)?;
        }
        seed.0 = opened.settings.seed.cast_unsigned();
    }
    Ok(BakedWorld {
        source,
        list,
        structures,
        level: opened.map(|opened| opened.level),
    })
}

fn preset_dimensions<'r>(
    registries: &'r Registries,
    preset: &str,
) -> Result<&'r DimensionEntries, WorldOpenError> {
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
    dimensions: Option<&'a DimensionEntries>,
    preset: &'a str,
    seed: i64,
    structures: StructureGeneration,
}

struct OpenedWorld {
    settings: WorldGenSettings,
    new_settings: bool,
    level: LevelDat,
    changed_level: bool,
}

impl OpenedWorld {
    fn structures(&self) -> StructureGeneration {
        if self.settings.generate_structures {
            StructureGeneration::On
        } else {
            StructureGeneration::Off
        }
    }
}

fn open_world(
    WorldSource(dir): &WorldSource,
    can_create: bool,
    registries: &Registries,
    new_world: &NewWorld,
    host: Option<Uuid>,
    stated_mode: Option<GameMode>,
) -> Result<OpenedWorld, WorldOpenError> {
    let level = match read_level_data_version(dir) {
        Ok(Some(found)) if found == VERSION.world_version => Some(read_level_dat_or_backup(dir)?),
        Ok(found) => return Err(version_error(dir, found)),
        Err(SaveError::Missing { .. }) if can_create => None,
        Err(error) => return Err(error.into()),
    };
    let (settings, new_settings) = match read_world_gen_settings(dir, registries) {
        Ok(settings) => (settings, false),
        Err(SaveError::Missing { .. }) if level.is_none() => {
            let dimensions = match new_world.dimensions {
                Some(given) => given.clone(),
                None => preset_dimensions(registries, new_world.preset)?.clone(),
            };
            let settings = WorldGenSettings {
                seed: new_world.seed,
                dimensions,
                bonus_chest: false,
                generate_structures: new_world.structures == StructureGeneration::On,
                legacy_custom_options: None,
            };
            (settings, true)
        }
        Err(error) => return Err(error.into()),
    };
    let read = level;
    let mut level = read.clone().unwrap_or_else(|| new_level(dir));
    if let Some(mode) = stated_mode {
        level.game_type = mode.id();
    }
    if !level.initialized {
        level.spawn = RespawnData::default();
        level.initialized = true;
    }
    level.singleplayer_uuid = host.or(level.singleplayer_uuid);
    Ok(OpenedWorld {
        settings,
        new_settings,
        changed_level: read.as_ref() != Some(&level),
        level,
    })
}

fn persist_world(
    WorldSave(dir): &WorldSave,
    registries: &Registries,
    opened: &OpenedWorld,
) -> Result<(), SaveError> {
    restore_level_dat_backup(dir)?;
    if opened.new_settings {
        write_world_gen_settings(dir, &opened.settings, registries)?;
    }
    if opened.changed_level {
        write_level_dat(dir, &opened.level)?;
    }
    Ok(())
}

fn version_error(dir: &Path, found: Option<i32>) -> WorldOpenError {
    WorldOpenError::DataVersion {
        dir: dir.to_owned(),
        found,
        expected: VERSION.world_version,
    }
}

fn new_level(dir: &Path) -> LevelDat {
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
        game_type: DefaultGameMode::default().0.id(),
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

    fn open(dir: &Path) -> Result<BakedWorld, WorldOpenError> {
        let new_world = NewWorld {
            dimensions: None,
            preset: "normal",
            seed: 42,
            structures: StructureGeneration::On,
        };
        dimension_list(
            test_registries(),
            Some(&WorldSource(dir.to_owned())),
            Some(&WorldSave(dir.to_owned())),
            &new_world,
            None,
            &mut WorldSeed(42),
            None,
        )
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
