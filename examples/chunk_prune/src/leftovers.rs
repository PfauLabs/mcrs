use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::Context;
use mcrs_minecraft_region_file::{external_file_name, external_file_pos};
use mcrs_voxel::{ColumnPos, RegionPos};

use crate::chunk_mask::ChunkMask;
use crate::commit::RegionSource;

pub struct ExternalFile {
    pub path: PathBuf,
    pub bytes: u64,
}

pub fn unreferenced(
    folder: &Path,
    paths: Vec<PathBuf>,
    removals: &BTreeMap<RegionPos, ChunkMask>,
    untouched: impl Fn(RegionPos) -> bool,
) -> anyhow::Result<Vec<ExternalFile>> {
    let mut regions: BTreeMap<RegionPos, Vec<(ColumnPos, PathBuf)>> = BTreeMap::new();
    for path in paths {
        if let Some(pos) = external_file_pos(&path)
            && path.file_name() == Some(external_file_name(pos).as_ref())
            && !untouched(RegionPos::from(pos))
        {
            regions.entry(pos.into()).or_default().push((pos, path));
        }
    }
    let mut found = Vec::new();
    for (region, files) in regions {
        let source = RegionSource::open(folder, region)?;
        if source
            .as_ref()
            .is_some_and(|source| source.damage().is_some())
        {
            continue;
        }
        let present: ChunkMask = source
            .iter()
            .flat_map(|source| source.header.present())
            .collect();
        let removed = removals.get(&region);
        for (pos, path) in files {
            if !present.contains(pos) || removed.is_some_and(|removed| removed.contains(pos)) {
                let bytes = fs::metadata(&path)
                    .with_context(|| path.display().to_string())?
                    .len();
                found.push(ExternalFile { path, bytes });
            }
        }
    }
    Ok(found)
}
