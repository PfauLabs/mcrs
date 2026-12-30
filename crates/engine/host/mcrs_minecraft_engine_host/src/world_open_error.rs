use bevy_app::AppExit;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::{Commands, Res};
use std::path::PathBuf;
use tracing::error;

use mcrs_minecraft_dimension_key::registry_keys::Dimension;
use mcrs_minecraft_engine_cells::StartError;
use mcrs_minecraft_engine_dimension::{WorldSave, WorldSource};
use mcrs_minecraft_engine_dimensions::DimensionError;
use mcrs_minecraft_resource::ResourceKeyBuf;
use mcrs_minecraft_save::{SaveError, SaveLock};

#[derive(Resource, Debug)]
pub struct FailedStart(pub WorldOpenError);

#[derive(Resource)]
pub struct WorldLock(pub SaveLock);

pub(crate) fn world_opened(failed: Option<Res<FailedStart>>) -> bool {
    failed.is_none()
}

pub fn fail_start(mut commands: Commands, error: WorldOpenError) {
    error!("the world does not open:\n{error}");
    commands.remove_resource::<WorldSource>();
    commands.remove_resource::<WorldSave>();
    commands.remove_resource::<WorldLock>();
    commands.insert_resource(FailedStart(error));
    commands.write_message(AppExit::error());
}

#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum WorldOpenError {
    #[error("{dir}: the world is open in another process")]
    Locked { dir: PathBuf },
    #[error(
        "{dir}: level.dat has DataVersion {}, expected {expected}",
        found.map_or_else(|| "none".to_owned(), |found| found.to_string())
    )]
    DataVersion {
        dir: PathBuf,
        found: Option<i32>,
        expected: i32,
    },
    #[error(transparent)]
    Save(#[from] SaveError),
    #[error("{0}")]
    Dimensions(String),
    #[error("the dimension {dimension} does not open: {error}")]
    Dimension {
        dimension: ResourceKeyBuf<Dimension>,
        #[source]
        error: DimensionError,
    },
    #[error("{dir}: the host state has a save directory but no level.dat that the world open read")]
    LevelNotOpened { dir: PathBuf },
    #[error(
        "the host reads the world from {read} and writes it to {written}, the two must be one folder"
    )]
    TwoFolders { read: PathBuf, written: PathBuf },
    #[error(
        "{dir}: the host holds a shared lock, a world that the server writes needs an exclusive lock"
    )]
    SharedLock { dir: PathBuf },
}

impl From<StartError> for WorldOpenError {
    fn from(error: StartError) -> Self {
        match error {
            StartError::Dimension { dimension, error } => Self::Dimension { dimension, error },
            StartError::Save(error) => Self::Save(error),
        }
    }
}
