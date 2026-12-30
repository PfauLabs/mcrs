use std::any::type_name;
use std::collections::BTreeMap;

use crate::engine_plugin::EnginePlugin;
use bevy_app::{App, Plugin, PreStartup};
use bevy_ecs::lifecycle::Add;
use bevy_ecs::observer::On;
use bevy_ecs::system::Commands;
use bevy_math::DVec3;
use mcrs_minecraft_core::{Difficulty, MaxViewDistance};
use mcrs_minecraft_dimension_key::registry_keys::Dimension as DimensionKey;
use mcrs_minecraft_engine_cells::{
    ChunkRecordCompression, DimensionExecutor, SynchronousChunkWrites,
};
use mcrs_minecraft_engine_column_lifecycle::ColumnTraceSender;
use mcrs_minecraft_engine_columns::HeightmapPredicatesPlugin;
use mcrs_minecraft_engine_dimension::{
    AddDimensionPlugins, Dimension, LevelEntropy, WorldSave, WorldSource, refuse_start,
};
use mcrs_minecraft_engine_dimensions::DimensionTemplate;
use mcrs_minecraft_engine_host::StartDifficulty;
use mcrs_minecraft_engine_shared::{
    DefaultOpLevel, OpList, PlayerOpLevel, SpawnOverride, WorldHost,
};
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_random::WorldSeed;
use mcrs_minecraft_region_file::{RecordCompression, SynchronousWrites};
use mcrs_minecraft_resource::ResourceKeyBuf;
use mcrs_minecraft_save::{SaveError, SaveLock};
use mcrs_minecraft_world_preset::dimension::StructureGeneration;

use crate::server_core_plugin::ServerCorePlugin;
use crate::world_folder::WorldFolder;
use crate::world_options::{
    PluginDimensions, PluginStructures, StartGameMode, WorldPresetName, bake_dimensions,
};
use mcrs_minecraft_engine_host::{WorldLock, WorldOpenError, fail_start};

pub struct DimensionWorldsPlugin {
    pub world: Option<WorldFolder>,
    pub column_traces: Option<ColumnTraceSender>,
    pub seed: u64,
    pub level_entropy: Option<u64>,
    pub preset: String,
    pub dimensions: Option<BTreeMap<ResourceKeyBuf<DimensionKey>, DimensionTemplate>>,
    pub structures: StructureGeneration,
    pub ops: OpList,
    pub default_op_level: u8,
    pub default_game_mode: Option<GameMode>,
    pub start_difficulty: Option<Difficulty>,
    pub host: Option<WorldHost>,
    pub spawn: Option<[f64; 3]>,
    pub synchronous_writes: SynchronousWrites,
    pub record_compression: RecordCompression,
    pub max_view_distance: MaxViewDistance,
    pub dimension_executor: DimensionExecutor,
}

impl Default for DimensionWorldsPlugin {
    fn default() -> Self {
        Self {
            world: None,
            column_traces: None,
            seed: 0,
            level_entropy: None,
            preset: "normal".to_owned(),
            dimensions: None,
            structures: StructureGeneration::On,
            ops: OpList::default(),
            default_op_level: 0,
            default_game_mode: None,
            start_difficulty: None,
            host: None,
            spawn: None,
            synchronous_writes: SynchronousWrites::On,
            record_compression: RecordCompression::Lz4,
            max_view_distance: MaxViewDistance::DEFAULT,
            dimension_executor: DimensionExecutor::default(),
        }
    }
}

impl Plugin for DimensionWorldsPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<ServerCorePlugin>() {
            refuse_start(app, self.name(), type_name::<ServerCorePlugin>());
            return;
        }
        app.insert_resource(WorldSeed(self.seed));
        app.insert_resource(LevelEntropy(
            self.level_entropy.unwrap_or_else(rand::random),
        ));
        app.insert_resource(SynchronousChunkWrites(self.synchronous_writes));
        app.insert_resource(ChunkRecordCompression(self.record_compression));
        app.insert_resource(self.dimension_executor);
        app.insert_resource(WorldPresetName(self.preset.clone()));
        app.insert_resource(PluginStructures(self.structures));
        if let Some(folder) = &self.world {
            let (WorldFolder::Save(dir) | WorldFolder::ReadOnly(dir)) = folder;
            let handed_in = app
                .world()
                .get_resource::<WorldLock>()
                .filter(|lock| lock.0.dir() == dir);
            let taken = match (folder, handed_in) {
                (WorldFolder::Save(dir), Some(lock)) if !lock.0.is_exclusive() => {
                    Err(WorldOpenError::SharedLock { dir: dir.clone() })
                }
                (_, Some(_)) => Ok(None),
                (WorldFolder::Save(dir), None) => SaveLock::take(dir).map(Some).map_err(lock_error),
                (WorldFolder::ReadOnly(dir), None) => SaveLock::share(dir)
                    .inspect(|lock| {
                        if lock.is_none() {
                            tracing::warn!(
                                "{}: no session.lock, so nothing stops a writer of this world",
                                dir.display()
                            );
                        }
                    })
                    .map_err(lock_error),
            };
            match taken {
                Ok(lock) => {
                    if let Some(lock) = lock {
                        app.insert_resource(WorldLock(lock));
                    }
                    app.insert_resource(WorldSource(dir.clone()));
                    if let WorldFolder::Save(dir) = folder {
                        app.insert_resource(WorldSave(dir.clone()));
                    }
                }
                Err(error) => {
                    fail_start(app.world_mut().commands(), error);
                    app.world_mut().flush();
                }
            }
        }
        if let Some(host) = &self.host {
            app.insert_resource(host.clone());
        }
        if let Some(dimensions) = &self.dimensions {
            app.insert_resource(PluginDimensions(dimensions.clone()));
        }
        app.insert_resource(self.ops.clone());
        app.insert_resource(DefaultOpLevel(PlayerOpLevel(self.default_op_level)));
        if let Some(mode) = self.default_game_mode {
            app.insert_resource(StartGameMode(mode));
        }
        if let Some(difficulty) = self.start_difficulty {
            app.insert_resource(StartDifficulty(difficulty));
        }
        if let Some(spawn) = self.spawn.map(DVec3::from_array) {
            app.insert_resource(SpawnOverride(spawn));
        }
        if let Some(traces) = &self.column_traces {
            app.insert_resource(traces.clone());
        }
        app.add_dimension_plugin(DimensionViewLimitPlugin(self.max_view_distance));
        app.add_systems(PreStartup, bake_dimensions);
        app.add_plugins(HeightmapPredicatesPlugin);
        app.add_plugins(EnginePlugin);
    }
}

#[derive(Clone)]
struct DimensionViewLimitPlugin(MaxViewDistance);

impl Plugin for DimensionViewLimitPlugin {
    fn build(&self, app: &mut App) {
        let limit = self.0;
        app.add_observer(move |added: On<Add<Dimension>>, mut commands: Commands| {
            commands.entity(added.entity).try_insert_if_new(limit);
        });
    }
}

fn lock_error(error: SaveError) -> WorldOpenError {
    match error {
        SaveError::Locked { dir } => WorldOpenError::Locked { dir },
        error => WorldOpenError::Save(error),
    }
}
