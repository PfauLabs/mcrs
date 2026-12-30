use std::ffi::OsStr;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use bevy_tasks::IoTaskPool;
use mcrs_minecraft_dimension_key::registry_keys::Dimension;
use mcrs_minecraft_engine_dimension::WorldSave;
use mcrs_minecraft_engine_dimensions::{
    DimensionError, DimensionOutcome, DimensionStorage, GeneratorTypes, ListedRecipe, OpenAtStart,
    RecipeField, RecipeSource,
};
use mcrs_minecraft_region_disk::region_dir;
use mcrs_minecraft_registries::Registries;
use mcrs_minecraft_resource::ResourceKeyBuf;
use mcrs_minecraft_save::{
    Autosave, DIMENSION_FOLDERS, DimensionFile, SaveError, StartDimension, StartListChange,
    read_dimension_file, read_world_gen_settings, write_dimension_file,
};
use mcrs_minecraft_world_preset::DimensionRecipe;
use mcrs_minecraft_world_preset::dimension::{DimensionEntry, StructureGeneration};

use crate::folder_claims::{AbsentFolder, FolderAccess, NamedFolder, resolved_path};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WorldAccess {
    Write,
    Read,
}

impl WorldAccess {
    pub(crate) fn of(save: Option<&WorldSave>) -> Self {
        match save {
            Some(_) => Self::Write,
            None => Self::Read,
        }
    }

    pub(crate) fn writes(self, storage: &DimensionStorage) -> bool {
        match storage {
            DimensionStorage::World => self == Self::Write,
            DimensionStorage::Folder(_) => true,
            DimensionStorage::ReadOnly(_) | DimensionStorage::Memory => false,
        }
    }
}

#[derive(Debug)]
pub(crate) struct NewDimensionFile {
    pub(crate) folder: PathBuf,
    pub(crate) file: DimensionFile,
    pub(crate) registries: Registries,
}

impl NewDimensionFile {
    pub(crate) async fn write(self) -> Result<(), SaveError> {
        IoTaskPool::get()
            .spawn(async move { write_dimension_file(&self.folder, &self.file, &self.registries) })
            .await
    }
}

#[derive(Clone, Debug)]
pub(crate) struct WorldFolder {
    pub(crate) path: PathBuf,
    pub(crate) access: WorldAccess,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct WorldValues {
    pub(crate) seed: i64,
    pub(crate) structures: StructureGeneration,
}

#[derive(Clone, Debug)]
pub(crate) struct AskedDimension {
    pub(crate) recipe: DimensionRecipe,
    pub(crate) storage: DimensionStorage,
    pub(crate) autosave: Autosave,
    pub(crate) open_at_start: OpenAtStart,
}

impl AskedDimension {
    fn start_change(&self) -> StartListChange {
        match self.open_at_start {
            OpenAtStart::Yes => StartListChange::Put(StartDimension {
                autosave: self.autosave,
            }),
            OpenAtStart::No => StartListChange::Remove,
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) enum OpeningAsk {
    Create(AskedDimension),
    Open(Autosave),
    OpenOrCreate(AskedDimension),
}

pub(crate) struct DimensionSources {
    pub(crate) dimension: ResourceKeyBuf<Dimension>,
    pub(crate) world: Option<WorldFolder>,
    pub(crate) values: WorldValues,
    pub(crate) listed: Option<ListedRecipe>,
    pub(crate) registries: Registries,
    pub(crate) generators: GeneratorTypes,
}

pub(crate) struct ResolvedDimension {
    pub(crate) recipe: DimensionRecipe,
    pub(crate) storage: DimensionStorage,
    pub(crate) folder: Option<NamedFolder>,
    pub(crate) autosave: Autosave,
    pub(crate) new_file: Option<NewDimensionFile>,
    pub(crate) start_change: Option<StartListChange>,
    pub(crate) outcome: DimensionOutcome,
    pub(crate) unused_source: Option<RecipeSource>,
}

struct SavedDimension {
    recipe: DimensionRecipe,
    storage: DimensionStorage,
    source: SavedSource,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SavedSource {
    OwnFile { unused: Option<RecipeSource> },
    Other,
}

impl DimensionSources {
    pub(crate) fn resolve(self, ask: OpeningAsk) -> Result<ResolvedDimension, DimensionError> {
        let saved = self.saved()?;
        match (ask, saved) {
            (OpeningAsk::Create(_), Some(_)) => Err(DimensionError::Saved),
            (OpeningAsk::Open(_), None) => Err(DimensionError::NoRecipe),
            (OpeningAsk::Open(autosave), Some(saved)) => {
                self.load(saved, autosave, DimensionOutcome::Loaded)
            }
            (OpeningAsk::OpenOrCreate(asked), Some(saved)) => {
                check_storage(&saved.storage, &asked.storage)?;
                let outcome = self
                    .first_difference(&saved.recipe, &asked.recipe)?
                    .map_or(DimensionOutcome::Loaded, DimensionOutcome::LoadedOther);
                Ok(ResolvedDimension {
                    start_change: (self.writes_world() && saved.source != SavedSource::Other)
                        .then(|| asked.start_change()),
                    ..self.load(saved, asked.autosave, outcome)?
                })
            }
            (OpeningAsk::Create(asked) | OpeningAsk::OpenOrCreate(asked), None) => {
                self.create(asked)
            }
        }
    }

    pub(crate) fn check_open_at_start(&self, asked: OpenAtStart) -> Result<(), DimensionError> {
        match self.saved() {
            Ok(Some(SavedDimension {
                source: SavedSource::Other,
                ..
            })) => Err(DimensionError::NoFileToOpenAtStart),
            Ok(Some(_)) => Ok(()),
            Ok(None) | Err(_) if asked == OpenAtStart::No => Ok(()),
            Ok(None) => Err(DimensionError::NoRecipe),
            Err(error) => Err(error),
        }
    }

    fn saved(&self) -> Result<Option<SavedDimension>, DimensionError> {
        if let Some(folder) = self.dimension_folder()? {
            match read_dimension_file(&folder, &self.registries) {
                Ok(DimensionFile { recipe, folder }) => {
                    return Ok(Some(SavedDimension {
                        recipe,
                        storage: folder.map_or(DimensionStorage::World, DimensionStorage::Folder),
                        source: SavedSource::OwnFile {
                            unused: self.source_beside_file(),
                        },
                    }));
                }
                Err(SaveError::Missing { .. }) => {}
                Err(error) => return Err(error.into()),
            }
        }
        if let Some(listed) = &self.listed {
            return Ok(Some(self.saved_in_world(&listed.entry)));
        }
        let Some(world) = &self.world else {
            return Ok(None);
        };
        match read_world_gen_settings(&world.path, &self.registries) {
            Ok(settings) => Ok(settings
                .dimensions
                .get(&self.dimension)
                .map(|entry| self.saved_in_world(entry))),
            Err(SaveError::Missing { .. }) => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    fn saved_in_world(&self, entry: &DimensionEntry) -> SavedDimension {
        let mut recipe = entry.recipe(self.values.seed);
        if self.values.structures == StructureGeneration::Off {
            recipe.structures = StructureGeneration::Off;
        }
        SavedDimension {
            recipe,
            storage: DimensionStorage::World,
            source: SavedSource::Other,
        }
    }

    fn source_beside_file(&self) -> Option<RecipeSource> {
        let source = self.listed.as_ref()?.source;
        match source {
            RecipeSource::DimensionFile | RecipeSource::ServerList => Some(source),
            RecipeSource::WorldSettings => None,
        }
    }

    fn dimension_folder(&self) -> Result<Option<PathBuf>, DimensionError> {
        let Some(world) = &self.world else {
            return Ok(None);
        };
        dimension_folder(&world.path, &self.dimension).map(Some)
    }

    fn first_difference(
        &self,
        saved: &DimensionRecipe,
        asked: &DimensionRecipe,
    ) -> Result<Option<RecipeField>, DimensionError> {
        let row = self
            .generators
            .get(saved.generator.location())
            .ok_or_else(|| DimensionError::NoGeneratorType(saved.generator.clone()))?;
        Ok(if saved.dimension_type != asked.dimension_type {
            Some(RecipeField::DimensionType)
        } else if (row.read)(&saved.generator)? != asked.generator {
            Some(RecipeField::Generator)
        } else if saved.seed != asked.seed {
            Some(RecipeField::Seed)
        } else if saved.structures != asked.structures {
            Some(RecipeField::Structures)
        } else {
            None
        })
    }

    fn load(
        &self,
        SavedDimension {
            recipe,
            storage,
            source,
        }: SavedDimension,
        autosave: Autosave,
        outcome: DimensionOutcome,
    ) -> Result<ResolvedDimension, DimensionError> {
        if self.generators.get(recipe.generator.location()).is_none() {
            return Err(DimensionError::NoGeneratorType(recipe.generator));
        }
        let folder = self.named_folder(&storage, AbsentFolder::Refuse)?;
        Ok(ResolvedDimension {
            recipe,
            storage: folder.as_ref().map_or(storage, NamedFolder::storage),
            folder,
            autosave,
            new_file: None,
            start_change: None,
            outcome,
            unused_source: match source {
                SavedSource::OwnFile { unused } => unused,
                SavedSource::Other => None,
            },
        })
    }

    fn create(&self, asked: AskedDimension) -> Result<ResolvedDimension, DimensionError> {
        let start_change = asked.start_change();
        let AskedDimension {
            recipe,
            storage,
            autosave,
            ..
        } = asked;
        if self
            .dimension
            .path()
            .split('/')
            .any(|part| DIMENSION_FOLDERS.contains(&part))
        {
            return Err(DimensionError::ReservedPath);
        }
        let named = match &storage {
            DimensionStorage::Folder(path) if path.to_str().is_none() => {
                return Err(DimensionError::FolderNotUnicode(path.clone()));
            }
            DimensionStorage::Folder(path) => Some(path.clone()),
            DimensionStorage::World | DimensionStorage::ReadOnly(_) | DimensionStorage::Memory => {
                None
            }
        };
        let own_folder = self.dimension_folder()?;
        if storage == DimensionStorage::World
            && let Some(own_folder) = &own_folder
            && has_region_file(&own_folder.join("region"))?
        {
            return Err(DimensionError::ColumnsWithoutRecipe);
        }
        let folder = self.named_folder(&storage, AbsentFolder::Make)?;
        let writes = self
            .world
            .as_ref()
            .is_some_and(|world| world.access.writes(&storage));
        let new_file = own_folder
            .filter(|_| writes)
            .map(|own_folder| NewDimensionFile {
                folder: own_folder,
                file: DimensionFile {
                    recipe: recipe.clone(),
                    folder: named,
                },
                registries: self.registries.clone(),
            });
        Ok(ResolvedDimension {
            recipe,
            storage: folder.as_ref().map_or(storage, NamedFolder::storage),
            folder,
            autosave,
            new_file,
            start_change: writes.then_some(start_change),
            outcome: DimensionOutcome::Created,
            unused_source: None,
        })
    }

    fn writes_world(&self) -> bool {
        self.world
            .as_ref()
            .is_some_and(|world| world.access == WorldAccess::Write)
    }

    fn named_folder(
        &self,
        storage: &DimensionStorage,
        absent: AbsentFolder,
    ) -> Result<Option<NamedFolder>, DimensionError> {
        let world = self.world.as_ref();
        let (path, access, absent) = match storage {
            DimensionStorage::World | DimensionStorage::Memory => return Ok(None),
            DimensionStorage::Folder(_) if world.is_some() && !self.writes_world() => {
                return Err(DimensionError::NoWriteRight);
            }
            DimensionStorage::Folder(path) => (path, FolderAccess::Write, absent),
            DimensionStorage::ReadOnly(path) => (path, FolderAccess::Read, AbsentFolder::Refuse),
        };
        let world = world.map(|world| world.path.as_path());
        NamedFolder::find(path, access, absent, world).map(Some)
    }
}

pub(crate) fn dimension_folder(
    world: &Path,
    key: &ResourceKeyBuf<Dimension>,
) -> Result<PathBuf, DimensionError> {
    region_dir(world, key)
        .and_then(|regions| regions.parent().map(Path::to_owned))
        .ok_or(DimensionError::OutsideSave)
}

pub(crate) fn check_storage(
    saved: &DimensionStorage,
    asked: &DimensionStorage,
) -> Result<(), DimensionError> {
    let same = match (saved, asked) {
        (DimensionStorage::Folder(saved), DimensionStorage::Folder(asked))
        | (DimensionStorage::ReadOnly(saved), DimensionStorage::ReadOnly(asked)) => {
            resolved_path(saved)? == resolved_path(asked)?
        }
        (saved, asked) => saved == asked,
    };
    if same {
        return Ok(());
    }
    Err(DimensionError::OtherStorage {
        saved: saved.clone(),
        asked: asked.clone(),
    })
}

fn has_region_file(regions: &Path) -> Result<bool, SaveError> {
    let io = |source| SaveError::Io {
        path: regions.to_owned(),
        source,
    };
    let entries = match fs::read_dir(regions) {
        Ok(entries) => entries,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(io(error)),
    };
    for entry in entries {
        if entry.map_err(io)?.path().extension() == Some(OsStr::new("mca")) {
            return Ok(true);
        }
    }
    Ok(false)
}
