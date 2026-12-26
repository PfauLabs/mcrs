use std::path::{Path, PathBuf, absolute};

use bevy_ecs::resource::Resource;
use mcrs_minecraft_dimension_key::registry_keys::Dimension;
use mcrs_minecraft_engine_dimensions::{DimensionError, DimensionStorage};
use mcrs_minecraft_resource::ResourceKeyBuf;
use mcrs_minecraft_save::{SaveError, SaveLock};
use tracing::warn;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FolderAccess {
    Write,
    Read,
}

impl FolderAccess {
    fn lock(self, folder: &Path) -> Result<Option<SaveLock>, SaveError> {
        match self {
            Self::Write => SaveLock::take(folder).map(Some),
            Self::Read => {
                let lock = SaveLock::share(folder)?;
                if lock.is_none() {
                    warn!(folder = %folder.display(), "a folder is read with no session.lock");
                }
                Ok(lock)
            }
        }
    }
}

struct FolderClaim {
    dimension: ResourceKeyBuf<Dimension>,
    save: Option<PathBuf>,
}

struct SaveClaim {
    root: PathBuf,
    access: FolderAccess,
}

pub(crate) struct ClaimedFolders {
    access: FolderAccess,
    folder: PathBuf,
    new_save: Option<PathBuf>,
}

impl ClaimedFolders {
    pub(crate) fn lock(&self) -> Result<HeldFolders, SaveError> {
        let save = match &self.new_save {
            Some(root) => self.access.lock(root)?,
            None => None,
        };
        Ok(HeldFolders {
            _save: save,
            _folder: self.access.lock(&self.folder)?,
        })
    }
}

pub(crate) struct HeldFolders {
    _save: Option<SaveLock>,
    _folder: Option<SaveLock>,
}

#[derive(Resource, Default)]
pub(crate) struct FolderClaims {
    folders: Vec<FolderClaim>,
    saves: Vec<SaveClaim>,
}

impl FolderClaims {
    pub(crate) fn claim(
        &mut self,
        dimension: &ResourceKeyBuf<Dimension>,
        storage: &DimensionStorage,
        world: Option<&Path>,
    ) -> Result<Option<ClaimedFolders>, DimensionError> {
        let (folder, access) = match storage {
            DimensionStorage::World | DimensionStorage::Memory => return Ok(None),
            DimensionStorage::Folder(folder) => (folder, FolderAccess::Write),
            DimensionStorage::ReadOnly(folder) => (folder, FolderAccess::Read),
        };
        let folder = full_path(folder)?;
        if let Some(world) = world
            && folder.starts_with(full_path(world)?)
        {
            return Err(DimensionError::InsideSave(folder));
        }
        let save = enclosing_save(&folder);
        let new_save = match &save {
            Some(root) => self.claim_save(root, access)?,
            None => None,
        };
        self.folders.push(FolderClaim {
            dimension: dimension.clone(),
            save,
        });
        Ok(Some(ClaimedFolders {
            access,
            folder,
            new_save,
        }))
    }

    pub(crate) fn release(&mut self, dimension: &ResourceKeyBuf<Dimension>) {
        self.folders.retain(|claim| claim.dimension != *dimension);
        let folders = &self.folders;
        self.saves.retain(|save| {
            folders
                .iter()
                .any(|claim| claim.save.as_ref() == Some(&save.root))
        });
    }

    fn claim_save(
        &mut self,
        root: &Path,
        access: FolderAccess,
    ) -> Result<Option<PathBuf>, DimensionError> {
        match self.saves.iter().find(|save| save.root == root) {
            Some(save) if save.access == access => Ok(None),
            Some(_) => Err(DimensionError::MixedWriteRights(root.to_owned())),
            None => {
                self.saves.push(SaveClaim {
                    root: root.to_owned(),
                    access,
                });
                Ok(Some(root.to_owned()))
            }
        }
    }
}

fn full_path(path: &Path) -> Result<PathBuf, SaveError> {
    absolute(path).map_err(|source| SaveError::Io {
        path: path.to_owned(),
        source,
    })
}

fn enclosing_save(folder: &Path) -> Option<PathBuf> {
    folder
        .ancestors()
        .skip(1)
        .find(|parent| parent.join("level.dat").is_file())
        .map(Path::to_owned)
}
