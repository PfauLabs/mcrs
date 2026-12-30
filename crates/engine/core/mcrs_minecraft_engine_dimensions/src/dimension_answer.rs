use std::fmt;
use std::path::PathBuf;

use bevy_ecs::entity::Entity;
use bevy_ecs::event::EntityEvent;
use bevy_ecs::world::World;
use mcrs_minecraft_dimension_key::registry_keys::{Dimension, DimensionType};
use mcrs_minecraft_resource::{ResourceKeyBuf, ResourceLocationBuf};
use mcrs_minecraft_save::{DeletionError, SaveError};
use mcrs_minecraft_world_preset::chunk_generator::ChunkGenerator;

use crate::dimension_template::DimensionStorage;
use crate::generator_types::GeneratorFailure;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecipeField {
    DimensionType,
    Generator,
    Seed,
    Structures,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DimensionOutcome {
    Created,
    Loaded,
    LoadedOther(RecipeField),
    AlreadyOpen,
    Done,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StoppedFiles {
    Unchanged,
    Written,
}

impl fmt::Display for StoppedFiles {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Unchanged => "the call did not change the files of the dimension",
            Self::Written => "the call wrote the files of the dimension",
        })
    }
}

#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum DimensionError {
    #[error("the dimension is open")]
    Open,
    #[error("the dimension is not open")]
    NotOpen,
    #[error("the dimension is saved")]
    Saved,
    #[error("the dimension has no recipe")]
    NoRecipe,
    #[error("the dimension is evicted and not yet closed")]
    Evicted,
    #[error("the storage of the dimension is {saved}, and the template asks for {asked}")]
    OtherStorage {
        saved: DimensionStorage,
        asked: DimensionStorage,
    },
    #[error("the server has no right to write the world")]
    NoWriteRight,
    #[error("the dimension holds the world spawn")]
    HoldsWorldSpawn,
    #[error("the server has no world spawn for the players of the dimension")]
    NoWorldSpawn,
    #[error("players are inside the dimension")]
    PlayersInside,
    #[error("a part of the path of the dimension key is the name of a data folder")]
    ReservedPath,
    #[error("a dimension with no file cannot open at the start")]
    NoFileToOpenAtStart,
    #[error("the folder {0} is inside the save of the server")]
    InsideSave(PathBuf),
    #[error("the path of the folder {0:?} is not valid Unicode")]
    FolderNotUnicode(PathBuf),
    #[error("the folder {0} does not exist")]
    NoFolder(PathBuf),
    #[error("another dimension uses the folder {0}")]
    FolderInUse(PathBuf),
    #[error("the save {0} already has a dimension with the other write right")]
    MixedWriteRights(PathBuf),
    #[error("the folder of the dimension holds columns and no recipe")]
    ColumnsWithoutRecipe,
    #[error("the dimension key leaves the world save")]
    OutsideSave,
    #[error("no dimension type {0}")]
    NoDimensionType(ResourceKeyBuf<DimensionType>),
    #[error("no plugin adds the generator type {}", .0.location())]
    NoGeneratorType(ChunkGenerator),
    #[error(transparent)]
    Generator(#[from] GeneratorFailure),
    #[error("no world preset {preset} with the dimension {dimension}")]
    NoPresetDimension {
        preset: ResourceLocationBuf,
        dimension: ResourceKeyBuf<Dimension>,
    },
    #[error("the dimension was not built: {0}")]
    NotBuilt(String),
    #[error("the server stops, and {0}")]
    ServerStops(StoppedFiles),
    #[error("the registries are not loaded")]
    NoRegistries,
    #[error(transparent)]
    Save(#[from] SaveError),
    #[error("the columns of the dimension were not all written")]
    NotWritten,
    #[error("a data folder of the dimension holds the dimension {0}")]
    HoldsDimension(ResourceKeyBuf<Dimension>),
    #[error("a data folder of the dimension holds the dimension of the folder {0}")]
    HoldsDimensionFolder(PathBuf),
}

impl From<DeletionError> for DimensionError {
    fn from(error: DeletionError) -> Self {
        match error {
            DeletionError::NoDimensionFile => Self::NoRecipe,
            DeletionError::HoldsDimension(key) => Self::HoldsDimension(key),
            DeletionError::HoldsDimensionFolder(folder) => Self::HoldsDimensionFolder(folder),
            DeletionError::Save(error) => Self::Save(error),
        }
    }
}

#[derive(EntityEvent, Debug)]
pub struct DimensionAnswer {
    #[event_target]
    pub request: Entity,
    pub key: ResourceKeyBuf<Dimension>,
    pub result: Result<DimensionOutcome, DimensionError>,
}

impl DimensionAnswer {
    pub fn deliver(self, world: &mut World) {
        let request = self.request;
        if world.get_entity(request).is_err() {
            return;
        }
        world.trigger(self);
        if let Ok(request) = world.get_entity_mut(request) {
            request.despawn();
        }
    }
}
