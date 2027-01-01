use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use mcrs_atomic_file::force_directory;
use mcrs_minecraft_dimension_key::registry_keys::Dimension;
use mcrs_minecraft_registries::Registries;
use mcrs_minecraft_resource::ResourceKeyBuf;
use mcrs_minecraft_world_preset::dimension::DimensionEntries;

use crate::delete_world::remove_entry;
use crate::dimension_file::{dimension_file_path, read_dimension_file};
use crate::level::{SaveError, read_world_gen_settings};
use crate::start_dimensions::read_start_dimensions;

pub const REGION_FOLDER: &str = "region";
pub const ENTITIES_FOLDER: &str = "entities";
pub const POI_FOLDER: &str = "poi";
const RECORD_FOLDERS: [&str; 3] = [REGION_FOLDER, ENTITIES_FOLDER, POI_FOLDER];
const DATA_FOLDER: &str = "data";

pub const DIMENSION_FOLDERS: [&str; 4] = [
    RECORD_FOLDERS[0],
    RECORD_FOLDERS[1],
    RECORD_FOLDERS[2],
    DATA_FOLDER,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DimensionRecords {
    InSave,
    InNamedFolder,
}

#[derive(Debug, thiserror::Error)]
pub enum DeletionError {
    #[error("the dimension has no dimension file")]
    NoDimensionFile,
    #[error("a data folder of the dimension holds the dimension {0}")]
    HoldsDimension(ResourceKeyBuf<Dimension>),
    #[error("a data folder of the dimension holds the dimension of the folder {0}")]
    HoldsDimensionFolder(PathBuf),
    #[error(transparent)]
    Save(#[from] SaveError),
}

#[derive(Debug)]
pub struct DimensionDeletion {
    world: PathBuf,
    folder: PathBuf,
    records: DimensionRecords,
    damage: Option<SaveError>,
}

impl DimensionDeletion {
    pub fn check(
        world: PathBuf,
        folder: PathBuf,
        dimension: &ResourceKeyBuf<Dimension>,
        listed: &[ResourceKeyBuf<Dimension>],
        registries: &Registries,
    ) -> Result<Self, DeletionError> {
        let (records, damage) = match read_dimension_file(&folder, registries) {
            Ok(file) if file.folder.is_some() => (DimensionRecords::InNamedFolder, None),
            Ok(_) => (DimensionRecords::InSave, None),
            Err(SaveError::Missing { .. }) => return Err(DeletionError::NoDimensionFile),
            Err(error @ SaveError::Io { .. }) => return Err(error.into()),
            Err(damage) => (DimensionRecords::InSave, Some(damage)),
        };
        let started = read_start_dimensions(&world)?;
        let generated = match read_world_gen_settings(&world, registries) {
            Ok(settings) => settings.dimensions,
            Err(SaveError::Missing { .. }) => DimensionEntries::default(),
            Err(error) => return Err(error.into()),
        };
        if let Some(inside) = listed
            .iter()
            .chain(started.keys())
            .chain(generated.keys())
            .find(|key| is_in_data_folder(key, dimension))
        {
            return Err(DeletionError::HoldsDimension(inside.clone()));
        }
        if let Some(inside) = dimension_inside(&folder)? {
            return Err(DeletionError::HoldsDimensionFolder(inside));
        }
        Ok(Self {
            world,
            folder,
            records,
            damage,
        })
    }

    #[must_use]
    pub fn world(&self) -> &Path {
        &self.world
    }

    #[must_use]
    pub fn damage(&self) -> Option<&SaveError> {
        self.damage.as_ref()
    }

    pub fn run(self) -> Result<(), SaveError> {
        let target = new_deleted_folder(&deleted_folder(&self.world))?;
        let records = match self.records {
            DimensionRecords::InSave => RECORD_FOLDERS.as_slice(),
            DimensionRecords::InNamedFolder => &[],
        };
        for folder in records.iter().chain([&DATA_FOLDER]) {
            let source = self.folder.join(folder);
            move_folder(&source, &target.join(folder))
                .and_then(|()| force_directory(&target))
                .and_then(|()| force_directory(&self.folder))
                .map_err(|error| io_error(&source, error))?;
        }
        Ok(())
    }
}

fn is_in_data_folder(
    key: &ResourceKeyBuf<Dimension>,
    dimension: &ResourceKeyBuf<Dimension>,
) -> bool {
    key.namespace() == dimension.namespace()
        && key
            .path()
            .strip_prefix(dimension.path())
            .and_then(|rest| rest.strip_prefix('/'))
            .and_then(|rest| rest.split('/').next())
            .is_some_and(|first| DIMENSION_FOLDERS.contains(&first))
}

fn dimension_inside(dimension: &Path) -> Result<Option<PathBuf>, SaveError> {
    let mut waiting: Vec<PathBuf> = DIMENSION_FOLDERS
        .iter()
        .map(|folder| dimension.join(folder))
        .collect();
    while let Some(folder) = waiting.pop() {
        if dimension_file_path(&folder).is_file() {
            return Ok(Some(folder));
        }
        let entries = match fs::read_dir(&folder) {
            Ok(entries) => entries,
            Err(error) if error.kind() == ErrorKind::NotFound => continue,
            Err(error) => return Err(io_error(&folder, error)),
        };
        for entry in entries {
            let entry = entry.map_err(|error| io_error(&folder, error))?;
            if entry
                .file_type()
                .map_err(|error| io_error(&folder, error))?
                .is_dir()
            {
                waiting.push(entry.path());
            }
        }
    }
    Ok(None)
}

pub fn empty_deleted_dimensions(world: &Path) -> Result<(), SaveError> {
    let deleted = deleted_folder(world);
    let entries: Vec<PathBuf> = match fs::read_dir(&deleted) {
        Ok(entries) => entries
            .map(|entry| entry.map(|entry| entry.path()))
            .collect::<io::Result<_>>()
            .map_err(|error| io_error(&deleted, error))?,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(io_error(&deleted, error)),
    };
    let mut result = Ok(());
    for entry in entries {
        if let Err(error) = remove_entry(&entry) {
            result = Err(io_error(&entry, error));
        }
    }
    result
}

fn deleted_folder(world: &Path) -> PathBuf {
    world.join("deleted")
}

fn new_deleted_folder(deleted: &Path) -> Result<PathBuf, SaveError> {
    let make = || {
        fs::create_dir_all(deleted)?;
        if let Some(world) = deleted.parent() {
            force_directory(world)?;
        }
        let mut last = 0_u64;
        for entry in fs::read_dir(deleted)? {
            let name = entry?.file_name();
            if let Some(number) = name.to_str().and_then(|name| name.parse().ok()) {
                last = last.max(number);
            }
        }
        let folder = loop {
            last = last.saturating_add(1);
            let folder = deleted.join(last.to_string());
            match fs::create_dir(&folder) {
                Err(error) if error.kind() == ErrorKind::AlreadyExists && last < u64::MAX => {}
                made => break made.map(|()| folder)?,
            }
        };
        force_directory(deleted)?;
        Ok(folder)
    };
    make().map_err(|error| io_error(deleted, error))
}

fn move_folder(source: &Path, target: &Path) -> io::Result<()> {
    match fs::rename(source, target) {
        Err(error) if error.kind() == ErrorKind::NotFound && !source.exists() => Ok(()),
        moved => moved,
    }
}

fn io_error(path: &Path, source: io::Error) -> SaveError {
    SaveError::Io {
        path: path.to_owned(),
        source,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;
    use std::sync::Barrier;

    #[test]
    fn two_deletes_at_the_same_time_choose_different_folders() {
        const DELETES: usize = 200;
        let deleted = std::env::temp_dir()
            .join(format!("mcrs-parallel-deletes-{}", std::process::id()))
            .join("deleted");
        let start = Barrier::new(2);
        let delete = || {
            (0..DELETES)
                .map(|_| {
                    start.wait();
                    new_deleted_folder(&deleted).map_err(|error| error.to_string())
                })
                .collect::<Vec<_>>()
        };
        let made: Vec<_> = std::thread::scope(|scope| {
            [scope.spawn(delete), scope.spawn(delete)]
                .into_iter()
                .flat_map(|made| made.join().expect("a delete thread"))
                .collect()
        });
        fs::remove_dir_all(deleted.parent().expect("the world folder")).expect("a world folder");
        let made: Result<BTreeSet<PathBuf>, String> = made.into_iter().collect();
        assert_eq!(made.map(|made| made.len()), Ok(2 * DELETES));
    }
}
