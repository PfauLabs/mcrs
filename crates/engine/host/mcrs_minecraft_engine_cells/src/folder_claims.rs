use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf, absolute};
use std::{io, mem};

use bevy_ecs::entity::Entity;
use bevy_ecs::resource::Resource;
use bevy_tasks::futures::check_ready;
use bevy_tasks::{IoTaskPool, Task};
use mcrs_minecraft_dimension_key::registry_keys::Dimension;
use mcrs_minecraft_engine_dimension::WorldSave;
use mcrs_minecraft_engine_dimensions::{DimensionError, DimensionStorage};
use mcrs_minecraft_resource::ResourceKeyBuf;
use mcrs_minecraft_save::{SaveError, SaveLock};
use tracing::warn;

use crate::dim_cells::DimCells;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FolderAccess {
    Write,
    Read,
}

impl FolderAccess {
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AbsentFolder {
    Make,
    Refuse,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct NamedFolder {
    access: FolderAccess,
    folder: PathBuf,
    save: Option<PathBuf>,
}

impl NamedFolder {
    pub(crate) fn find(
        path: &Path,
        access: FolderAccess,
        absent: AbsentFolder,
        world: Option<&Path>,
    ) -> Result<Self, DimensionError> {
        let folder = resolved_path(path)?;
        if let Some(world) = world
            && folder.starts_with(resolved_path(world)?)
        {
            return Err(DimensionError::InsideSave(path.to_owned()));
        }
        if absent == AbsentFolder::Refuse && !folder.is_dir() {
            return Err(DimensionError::NoFolder(path.to_owned()));
        }
        let save = folder
            .ancestors()
            .find(|parent| {
                parent.join("level.dat").is_file() || parent.join("level.dat_old").is_file()
            })
            .map(Path::to_owned);
        Ok(Self {
            access,
            folder,
            save,
        })
    }

    pub(crate) fn storage(&self) -> DimensionStorage {
        match self.access {
            FolderAccess::Write => DimensionStorage::Folder(self.folder.clone()),
            FolderAccess::Read => DimensionStorage::ReadOnly(self.folder.clone()),
        }
    }

    fn directories(&self) -> impl Iterator<Item = &Path> {
        let save = self.save.as_deref().filter(|save| *save != self.folder);
        save.into_iter().chain([self.folder.as_path()])
    }

    fn conflict(&self, asked: &Self) -> Option<DimensionError> {
        let writes = self.access == FolderAccess::Write || asked.access == FolderAccess::Write;
        if self.folder == asked.folder && writes {
            return Some(DimensionError::FolderInUse(asked.folder.clone()));
        }
        if self.access == asked.access {
            return None;
        }
        self.directories()
            .find(|used| asked.directories().any(|directory| directory == *used))
            .map(|shared| DimensionError::MixedWriteRights(shared.to_owned()))
    }
}

pub(crate) fn resolved_path(path: &Path) -> Result<PathBuf, SaveError> {
    resolve_links(path).map_err(|source| SaveError::Io {
        path: path.to_owned(),
        source,
    })
}

fn resolve_links(path: &Path) -> io::Result<PathBuf> {
    let mut resolved = PathBuf::new();
    for part in absolute(path)?.components() {
        match part {
            Component::ParentDir => {
                resolved.pop();
            }
            Component::Normal(name) => {
                resolved.push(name);
                match resolved.canonicalize() {
                    Ok(real) => resolved = real,
                    Err(error) if error.kind() == ErrorKind::NotFound => {}
                    Err(error) => return Err(error),
                }
            }
            part => resolved.push(part),
        }
    }
    Ok(resolved)
}

pub(crate) struct FoldersToLock {
    access: FolderAccess,
    directories: Vec<PathBuf>,
}

pub(crate) struct TakenLock {
    directory: PathBuf,
    lock: Option<SaveLock>,
}

impl FoldersToLock {
    pub(crate) fn lock(self) -> Result<Vec<TakenLock>, SaveError> {
        if self.access == FolderAccess::Write {
            for directory in &self.directories {
                if SaveLock::is_held(directory)? {
                    return Err(SaveError::Locked {
                        dir: directory.clone(),
                    });
                }
            }
        }
        self.directories
            .into_iter()
            .map(|directory| {
                Ok(TakenLock {
                    lock: self.access.lock(&directory)?,
                    directory,
                })
            })
            .collect()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ClaimState {
    Opening,
    Open(Entity),
    Closing(Entity),
}

struct FolderClaim {
    dimension: ResourceKeyBuf<Dimension>,
    folder: NamedFolder,
    state: ClaimState,
}

enum LockState {
    Taking,
    Held(Option<SaveLock>),
    Releasing(Task<()>),
}

struct FolderLock {
    directory: PathBuf,
    access: FolderAccess,
    state: LockState,
}

pub(crate) enum Claimed {
    AfterAnotherLock,
    Locked,
    ToLock(FoldersToLock),
}

#[derive(Resource, Default)]
pub(crate) struct FolderClaims {
    claims: Vec<FolderClaim>,
    locks: Vec<FolderLock>,
}

impl FolderClaims {
    pub(crate) fn claim(
        &mut self,
        dimension: &ResourceKeyBuf<Dimension>,
        folder: &NamedFolder,
    ) -> Result<Claimed, DimensionError> {
        self.locks.retain_mut(|lock| match &mut lock.state {
            LockState::Releasing(release) => check_ready(release).is_none(),
            LockState::Taking | LockState::Held(_) => true,
        });
        let conflict = self
            .claims
            .iter()
            .filter(|claim| !matches!(claim.state, ClaimState::Closing(_)))
            .find_map(|claim| claim.folder.conflict(folder));
        if let Some(conflict) = conflict {
            return Err(conflict);
        }
        let mut directories = Vec::new();
        for directory in folder.directories() {
            match self.locks.iter().find(|lock| lock.directory == directory) {
                None => directories.push(directory.to_owned()),
                Some(FolderLock {
                    access,
                    state: LockState::Held(_),
                    ..
                }) if *access == folder.access => {}
                Some(_) => return Ok(Claimed::AfterAnotherLock),
            }
        }
        self.locks
            .extend(directories.iter().map(|directory| FolderLock {
                directory: directory.clone(),
                access: folder.access,
                state: LockState::Taking,
            }));
        self.claims.push(FolderClaim {
            dimension: dimension.clone(),
            folder: folder.clone(),
            state: ClaimState::Opening,
        });
        if directories.is_empty() {
            return Ok(Claimed::Locked);
        }
        Ok(Claimed::ToLock(FoldersToLock {
            access: folder.access,
            directories,
        }))
    }

    pub(crate) fn waits_for_close(&self, folder: &NamedFolder) -> bool {
        self.claims.iter().any(|claim| {
            matches!(claim.state, ClaimState::Closing(_)) && claim.folder.folder == folder.folder
        })
    }

    pub(crate) fn hold(&mut self, taken: Vec<TakenLock>) {
        for TakenLock { directory, lock } in taken {
            if let Some(held) = self
                .locks
                .iter_mut()
                .find(|held| held.directory == directory)
            {
                held.state = LockState::Held(lock);
            }
        }
    }

    pub(crate) fn opened(&mut self, dimension: &ResourceKeyBuf<Dimension>, label: Entity) {
        for claim in &mut self.claims {
            if claim.dimension == *dimension && claim.state == ClaimState::Opening {
                claim.state = ClaimState::Open(label);
            }
        }
    }

    pub(crate) fn close(&mut self, label: Entity) {
        for claim in &mut self.claims {
            if claim.state == ClaimState::Open(label) {
                claim.state = ClaimState::Closing(label);
            }
        }
    }

    pub(crate) fn release_failed(&mut self, dimension: &ResourceKeyBuf<Dimension>) {
        self.claims
            .retain(|claim| claim.dimension != *dimension || claim.state != ClaimState::Opening);
        self.release_unused_locks();
    }

    pub(crate) fn any_closing(&self) -> bool {
        self.claims
            .iter()
            .any(|claim| matches!(claim.state, ClaimState::Closing(_)))
    }

    pub(crate) fn release_closed(&mut self, cells: Option<&DimCells>) {
        self.claims.retain(|claim| match claim.state {
            ClaimState::Closing(label) => cells.is_some_and(|cells| cells.holds_writes(label)),
            ClaimState::Opening | ClaimState::Open(_) => true,
        });
        self.release_unused_locks();
    }

    fn release_unused_locks(&mut self) {
        let claims = &self.claims;
        self.locks.retain_mut(|lock| {
            let used = claims.iter().any(|claim| {
                claim
                    .folder
                    .directories()
                    .any(|directory| directory == lock.directory)
            });
            if used {
                return true;
            }
            match mem::replace(&mut lock.state, LockState::Held(None)) {
                LockState::Taking | LockState::Held(None) => false,
                LockState::Held(Some(held)) => {
                    let release = IoTaskPool::get().spawn(async move { drop(held) });
                    lock.state = LockState::Releasing(release);
                    true
                }
                releasing @ LockState::Releasing(_) => {
                    lock.state = releasing;
                    true
                }
            }
        });
    }
}
