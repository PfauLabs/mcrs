use std::fs::{self, File};
use std::io::{self, ErrorKind, Read, Seek, Write};
use std::path::{Path, PathBuf};

use anyhow::Context;
use mcrs_atomic_file::replace_file;
use mcrs_minecraft_region_file::{RegionHeader, region_file_name};
use mcrs_voxel::{ColumnPos, RegionPos};

use crate::chunk_mask::ChunkMask;
use crate::report::UntouchedRegion;

pub struct RegionSource {
    path: PathBuf,
    file: File,
    header: RegionHeader,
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

    pub fn present(&self) -> impl Iterator<Item = ColumnPos> + '_ {
        self.header.present()
    }

    pub fn damage(&self) -> Option<UntouchedRegion> {
        let damage = self.header.check().err()?;
        Some(UntouchedRegion {
            path: self.path.clone(),
            damage,
        })
    }

    pub fn without(mut self, removed: &ChunkMask) -> Option<Self> {
        if !self.header.present().any(|pos| removed.contains(pos)) {
            return None;
        }
        self.header.retain(|pos| !removed.contains(pos));
        Some(self)
    }

    pub fn freed(&self) -> u64 {
        let after = if self.header.is_empty() {
            0
        } else {
            self.header.packed_bytes()
        };
        self.header.file_bytes().saturating_sub(after)
    }

    pub fn read(&self, bytes: &mut Vec<u8>) -> anyhow::Result<()> {
        if self.header.is_empty() {
            return Ok(());
        }
        read_whole(&self.file, bytes).with_context(|| self.path.display().to_string())
    }

    pub fn commit(&self, region: &[u8], packed: &mut Vec<u8>) -> anyhow::Result<()> {
        let committed = if self.header.is_empty() {
            fs::remove_file(&self.path).map_err(anyhow::Error::from)
        } else {
            self.header
                .pack(region, packed)
                .map_err(anyhow::Error::from)
                .and_then(|()| {
                    Ok(replace_file(&self.path, |file| {
                        file.write_all(packed)?;
                        file.sync_all()
                    })?)
                })
        };
        committed.with_context(|| self.path.display().to_string())
    }
}

pub fn read_whole(mut file: &File, bytes: &mut Vec<u8>) -> io::Result<()> {
    bytes.clear();
    let length = file.metadata()?.len();
    bytes.reserve(usize::try_from(length).map_err(io::Error::other)?);
    file.rewind()?;
    file.read_to_end(bytes)?;
    Ok(())
}
