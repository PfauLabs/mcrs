use std::fs::{self, File};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use anyhow::Context;
use mcrs_atomic_file::replace_file;
use mcrs_minecraft_region_file::{RegionErrorKind, RegionHeader, region_file_name};
use mcrs_voxel::RegionPos;

use crate::chunk_mask::ChunkMask;

pub struct FileEdit {
    path: PathBuf,
    file: File,
    kept: RegionHeader,
}

pub struct RegionSource {
    path: PathBuf,
    file: File,
    pub header: RegionHeader,
}

impl RegionSource {
    pub fn open(folder: &Path, pos: RegionPos) -> anyhow::Result<Option<Self>> {
        let path = folder.join(region_file_name(pos));
        let opened = match File::open(&path) {
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            opened => opened.and_then(|file| Ok((RegionHeader::load(pos, &file)?, file))),
        };
        let (header, file) = opened.with_context(|| path.display().to_string())?;
        Ok(Some(Self { path, file, header }))
    }

    pub fn damage(&self) -> Option<(PathBuf, RegionErrorKind)> {
        let damage = self.header.check().err()?;
        Some((self.path.clone(), damage))
    }

    pub fn without(self, removed: &ChunkMask) -> Option<FileEdit> {
        let Self {
            path,
            file,
            header: mut kept,
        } = self;
        if !kept.present().any(|pos| removed.contains(pos)) {
            return None;
        }
        kept.retain(|pos| !removed.contains(pos));
        Some(FileEdit { path, file, kept })
    }
}

impl FileEdit {
    pub fn freed(&self) -> u64 {
        let after = if self.kept.is_empty() {
            0
        } else {
            self.kept.packed_bytes()
        };
        self.kept.file_bytes().saturating_sub(after)
    }

    pub fn pack(&self, bytes: &mut Vec<u8>) -> anyhow::Result<()> {
        if self.kept.is_empty() {
            return Ok(());
        }
        self.kept
            .pack(&self.file, bytes)
            .with_context(|| self.path.display().to_string())
    }
}

pub fn commit(edit: &FileEdit, bytes: &[u8]) -> anyhow::Result<()> {
    let path = &edit.path;
    if edit.kept.is_empty() {
        return fs::remove_file(path).with_context(|| path.display().to_string());
    }
    replace_file(path, bytes).with_context(|| path.display().to_string())
}
