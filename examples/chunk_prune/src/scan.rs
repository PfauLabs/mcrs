use std::collections::BTreeMap;
use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::sync::mpsc;

use anyhow::Context;
use mcrs_minecraft_region_file::{
    RawPayload, RawRecord, RecordDecoder, RegionHeader, external_file_name, region_file_name,
    region_file_pos,
};
use mcrs_minecraft_save::{ENTITIES_FOLDER, POI_FOLDER, REGION_FOLDER};
use mcrs_voxel::{ColumnPos, RegionPos};

use crate::chunk_mask::ChunkMask;
use crate::commit::{RegionSource, read_whole};
use crate::dimension::{Dimension, entries};
use crate::inhabited_time;
use crate::report::UntouchedRegion;

#[derive(Debug)]
pub struct RegionScan {
    pub present: ChunkMask,
    pub keep: ChunkMask,
    pub damage: Option<UntouchedRegion>,
}

impl RegionScan {
    pub fn candidates(&self) -> ChunkMask {
        self.present.clone().without(&self.keep)
    }
}

#[derive(Default)]
struct Workspace {
    region: Vec<u8>,
    nbt: Vec<u8>,
    decoder: RecordDecoder,
}

pub fn scan(
    dimension: &Dimension,
    max_ticks: u64,
    forced: &[ColumnPos],
) -> anyhow::Result<BTreeMap<RegionPos, RegionScan>> {
    let folder = dimension.folder(REGION_FOLDER);
    let (returned, free) = mpsc::channel();
    let (found, scanned) = mpsc::channel();
    for _ in 0..rayon::current_num_threads() + 2 {
        returned.send(Workspace::default())?;
    }
    rayon::in_place_scope(|scope| {
        for (path, pos) in region_files(&folder)? {
            let mut workspace = free.recv()?;
            File::open(&path)
                .and_then(|file| read_whole(&file, &mut workspace.region))
                .with_context(|| path.display().to_string())?;
            let (returned, found) = (returned.clone(), found.clone());
            scope.spawn(move |_| {
                let region = workspace.scan(dimension, pos, max_ticks, forced);
                let _ = found.send(region.map(|region| (pos, region)));
                let _ = returned.send(workspace);
            });
        }
        anyhow::Ok(())
    })?;
    drop(found);
    scanned.into_iter().collect()
}

fn region_files(folder: &Path) -> anyhow::Result<Vec<(PathBuf, RegionPos)>> {
    let mut paths = entries(folder)?;
    paths.sort_unstable();
    Ok(paths
        .into_iter()
        .filter_map(|path| region_file_pos(&path).map(|pos| (path, pos)))
        .collect())
}

impl Workspace {
    fn scan(
        &mut self,
        dimension: &Dimension,
        pos: RegionPos,
        max_ticks: u64,
        forced: &[ColumnPos],
    ) -> anyhow::Result<RegionScan> {
        let folder = dimension.folder(REGION_FOLDER);
        let header = RegionHeader::of_region(pos, &self.region);
        let present: ChunkMask = header.present().collect();
        let mut region = RegionScan {
            keep: present.clone(),
            present,
            damage: None,
        };
        if let Err(damage) = header.check() {
            let path = folder.join(region_file_name(pos));
            region.damage = Some(UntouchedRegion { path, damage });
            region.keep = ChunkMask::FULL;
            return Ok(region);
        }
        region.keep = header
            .records(&self.region)
            .filter(|(at, record)| {
                let time = record.as_ref().ok().and_then(|record| {
                    inhabited_time_of(&mut self.decoder, &mut self.nbt, &folder, *at, record)
                });
                time.and_then(|time| u64::try_from(time).ok())
                    .is_none_or(|time| time > max_ticks)
            })
            .map(|(at, _)| at)
            .chain(
                forced
                    .iter()
                    .copied()
                    .filter(|&at| RegionPos::from(at) == pos && region.present.contains(at)),
            )
            .collect();
        if !region.candidates().is_empty() {
            region.damage = damaged_companion(dimension, pos)?;
            if region.damage.is_some() {
                region.keep = region.present.clone();
            }
        }
        Ok(region)
    }
}

fn damaged_companion(
    dimension: &Dimension,
    pos: RegionPos,
) -> anyhow::Result<Option<UntouchedRegion>> {
    for folder in [ENTITIES_FOLDER, POI_FOLDER] {
        let source = RegionSource::open(&dimension.folder(folder), pos)?;
        if let Some(damage) = source.and_then(|source| source.damage()) {
            return Ok(Some(damage));
        }
    }
    Ok(None)
}

fn inhabited_time_of(
    decoder: &mut RecordDecoder,
    nbt: &mut Vec<u8>,
    folder: &Path,
    pos: ColumnPos,
    record: &RawRecord<'_>,
) -> Option<i64> {
    match record.payload {
        RawPayload::InRegion(payload) => {
            inhabited_time::read(decoder.read(record.method, payload), nbt)
        }
        RawPayload::External => {
            let file = File::open(folder.join(external_file_name(pos))).ok()?;
            inhabited_time::read(decoder.read(record.method, BufReader::new(file)), nbt)
        }
    }
}
