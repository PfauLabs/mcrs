use std::collections::BTreeSet;
use std::path::PathBuf;

use crate::engine_plugin::EnginePlugin;
use bevy_app::{App, Plugin, PreStartup};
use bevy_math::DVec3;
use mcrs_minecraft_core::Difficulty;
use mcrs_minecraft_dimension_key::registry_keys::Dimension;
use mcrs_minecraft_engine_cells::{ChunkRecordCompression, SynchronousChunkWrites};
use mcrs_minecraft_engine_column_lifecycle::ColumnTraceSender;
use mcrs_minecraft_engine_columns::HeightmapPredicatesPlugin;
use mcrs_minecraft_engine_dimension::{LevelEntropy, WorldSave};
use mcrs_minecraft_engine_host::StartDifficulty;
use mcrs_minecraft_engine_shared::{
    DefaultOpLevel, OpList, PlayerOpLevel, SpawnOverride, WorldHost,
};
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_random::WorldSeed;
use mcrs_minecraft_region_file::{RecordCompression, SynchronousWrites};
use mcrs_minecraft_resource::ResourceKeyBuf;
use mcrs_minecraft_save::{SaveError, SaveLock};
use mcrs_minecraft_world_preset::dimension::{Dimensions, StructureGeneration};

use crate::require::require;
use crate::server_core_plugin::ServerCorePlugin;
use crate::world_options::{
    PluginDimensions, PluginStructures, StartGameMode, WorldPresetName, bake_dimensions,
};
use mcrs_minecraft_engine_host::{WorldLock, WorldOpenError, fail_start};

pub struct DimensionWorldsPlugin {
    pub world: Option<PathBuf>,
    pub column_traces: Option<ColumnTraceSender>,
    pub seed: u64,
    pub level_entropy: Option<u64>,
    pub preset: String,
    pub dimensions: Option<Dimensions>,
    pub structures: StructureGeneration,
    pub dimensions_without_structures: BTreeSet<ResourceKeyBuf<Dimension>>,
    pub ops: OpList,
    pub default_op_level: u8,
    pub default_game_mode: Option<GameMode>,
    pub start_difficulty: Option<Difficulty>,
    pub host: Option<WorldHost>,
    pub spawn: Option<[f64; 3]>,
    pub synchronous_writes: SynchronousWrites,
    pub record_compression: RecordCompression,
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
            dimensions_without_structures: BTreeSet::new(),
            ops: OpList::default(),
            default_op_level: 0,
            default_game_mode: None,
            start_difficulty: None,
            host: None,
            spawn: None,
            synchronous_writes: SynchronousWrites::On,
            record_compression: RecordCompression::Lz4,
        }
    }
}

impl Plugin for DimensionWorldsPlugin {
    fn build(&self, app: &mut App) {
        require::<Self, ServerCorePlugin>(app);
        app.insert_resource(WorldSeed(self.seed));
        app.insert_resource(LevelEntropy(
            self.level_entropy.unwrap_or_else(rand::random),
        ));
        app.insert_resource(SynchronousChunkWrites(self.synchronous_writes));
        app.insert_resource(ChunkRecordCompression(self.record_compression));
        app.insert_resource(WorldPresetName(self.preset.clone()));
        app.insert_resource(PluginStructures {
            world: self.structures,
            without: self.dimensions_without_structures.clone(),
        });
        if let Some(world) = &self.world {
            let handed_in = app
                .world()
                .get_resource::<WorldLock>()
                .is_some_and(|lock| lock.0.dir() == world);
            let locked = handed_in
                || match SaveLock::take(world) {
                    Ok(lock) => {
                        app.insert_resource(WorldLock(lock));
                        true
                    }
                    Err(error) => {
                        let error = match error {
                            SaveError::Locked { dir } => WorldOpenError::Locked { dir },
                            error => WorldOpenError::Save(error),
                        };
                        fail_start(app.world_mut().commands(), error);
                        app.world_mut().flush();
                        false
                    }
                };
            if locked {
                app.insert_resource(WorldSave(world.clone()));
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
        app.add_systems(PreStartup, bake_dimensions);
        app.add_plugins(HeightmapPredicatesPlugin);
        app.add_plugins(EnginePlugin);
    }
}
