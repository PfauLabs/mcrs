use std::collections::BTreeMap;
use std::fs::File;
use std::io::{self, BufReader, Read};
use std::path::{Path, PathBuf};
use std::sync::mpsc;

use anyhow::Context;
use mcrs_minecraft_region_file::{
    RawPayload, RawRecord, RecordDecoder, RegionErrorKind, RegionHeader, external_file_name,
    region_file_name, region_file_pos,
};
use mcrs_voxel::{ColumnPos, RegionPos};

use crate::chunk_mask::ChunkMask;
use crate::dimension::{Dimension, REGION, entries};
use crate::inhabited_time;

#[derive(Debug, Default)]
pub struct RegionScan {
    pub present: ChunkMask,
    pub keep: ChunkMask,
}

#[derive(Debug, Default)]
pub struct DimensionScan {
    pub regions: BTreeMap<RegionPos, RegionScan>,
    pub damaged: BTreeMap<RegionPos, RegionErrorKind>,
}

#[derive(Default)]
struct Workspace {
    region: Vec<u8>,
    nbt: Vec<u8>,
    decoder: RecordDecoder,
}

struct Scanned {
    pos: RegionPos,
    masks: RegionScan,
    header: Result<(), RegionErrorKind>,
}

pub fn scan(dimension: &Dimension, max_ticks: u64) -> anyhow::Result<DimensionScan> {
    let folder = dimension.folder(REGION);
    let (returned, free) = mpsc::channel();
    let (found, scanned) = mpsc::channel();
    for _ in 0..rayon::current_num_threads() + 2 {
        returned.send(Workspace::default())?;
    }
    rayon::in_place_scope(|scope| {
        for (path, pos) in region_files(&folder)? {
            let mut workspace = free.recv()?;
            read_whole(&path, &mut workspace.region).with_context(|| path.display().to_string())?;
            let (returned, found, folder) = (returned.clone(), found.clone(), &folder);
            scope.spawn(move |_| {
                let _ = found.send(workspace.scan(folder, pos, max_ticks));
                let _ = returned.send(workspace);
            });
        }
        anyhow::Ok(())
    })?;
    drop(found);
    let mut scan = DimensionScan::default();
    for Scanned { pos, masks, header } in scanned {
        scan.regions.insert(pos, masks);
        if let Err(damage) = header {
            scan.damaged.insert(pos, damage);
        }
    }
    Ok(scan)
}

fn region_files(folder: &Path) -> anyhow::Result<Vec<(PathBuf, RegionPos)>> {
    let mut paths = entries(folder)?;
    paths.sort_unstable();
    Ok(paths
        .into_iter()
        .filter_map(|path| {
            let pos = region_file_pos(&path)?;
            let named = path.file_name() == Some(region_file_name(pos).as_ref());
            named.then_some((path, pos))
        })
        .collect())
}

fn read_whole(path: &Path, bytes: &mut Vec<u8>) -> io::Result<()> {
    bytes.clear();
    let mut file = File::open(path)?;
    let length = file.metadata()?.len();
    bytes.reserve(usize::try_from(length).map_err(io::Error::other)?);
    file.read_to_end(bytes)?;
    Ok(())
}

impl Workspace {
    fn scan(&mut self, folder: &Path, pos: RegionPos, max_ticks: u64) -> Scanned {
        let header = RegionHeader::of_region(pos, &self.region);
        let present: ChunkMask = header.present().collect();
        let checked = header.check();
        let keep = if checked.is_err() {
            present.clone()
        } else {
            header
                .records(&self.region)
                .filter(|(pos, record)| {
                    let time = record.as_ref().ok().and_then(|record| {
                        inhabited_time_of(&mut self.decoder, &mut self.nbt, folder, *pos, record)
                    });
                    time.and_then(|time| u64::try_from(time).ok())
                        .is_none_or(|time| time > max_ticks)
                })
                .map(|(pos, _)| pos)
                .collect()
        };
        Scanned {
            pos,
            masks: RegionScan { present, keep },
            header: checked,
        }
    }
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
