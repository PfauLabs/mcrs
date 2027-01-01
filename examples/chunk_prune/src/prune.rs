use std::collections::BTreeMap;
use std::fs;
use std::sync::mpsc;

use anyhow::Context;
use mcrs_atomic_file::force_directory;
use mcrs_minecraft_save::{ENTITIES_FOLDER, POI_FOLDER, REGION_FOLDER};
use mcrs_voxel::{ColumnPos, RegionPos};

use crate::arguments::{Arguments, Mode};
use crate::chunk_mask::{ChunkMask, within_radius};
use crate::commit::RegionSource;
use crate::dimension::{Dimension, entries};
use crate::leftovers::unreferenced;
use crate::report::Report;
use crate::scan::{RegionScan, scan};

const FOLDERS: [&str; 3] = [ENTITIES_FOLDER, POI_FOLDER, REGION_FOLDER];

#[derive(Default)]
struct Workspace {
    region: Vec<u8>,
    packed: Vec<u8>,
}

type Removals = BTreeMap<RegionPos, ChunkMask>;

pub fn prune(
    dimension: &Dimension,
    arguments: &Arguments,
    forced: &[ColumnPos],
) -> anyhow::Result<Report> {
    let regions = scan(dimension, arguments.max_ticks, forced)?;
    let removals = removals(&regions, arguments.radius);
    let mut freed = 0;
    for folders in [&[ENTITIES_FOLDER, POI_FOLDER][..], &[REGION_FOLDER]] {
        freed += rewrite(dimension, folders, &removals, arguments.mode)?;
    }
    freed += remove_external_files(dimension, &regions, &removals, arguments.mode)?;
    Ok(Report {
        dimension: dimension.name.clone(),
        mode: arguments.mode,
        regions: regions.len(),
        chunks: regions.values().map(|region| region.present.count()).sum(),
        removed: removals.values().map(ChunkMask::count).sum(),
        freed,
        untouched: regions
            .into_values()
            .filter_map(|region| region.damage)
            .collect(),
    })
}

fn removals(regions: &BTreeMap<RegionPos, RegionScan>, radius: u8) -> Removals {
    regions
        .iter()
        .filter_map(|(&pos, region)| {
            let candidates = region.candidates();
            if candidates.is_empty() {
                return None;
            }
            let near = within_radius(pos, radius, |pos| {
                regions.get(&pos).map(|region| &region.keep)
            });
            let removed = candidates.without(&near);
            (!removed.is_empty()).then_some((pos, removed))
        })
        .collect()
}

fn rewrite(
    dimension: &Dimension,
    folders: &[&str],
    removals: &Removals,
    mode: Mode,
) -> anyhow::Result<u64> {
    let (returned, free) = mpsc::channel();
    for _ in 0..rayon::current_num_threads() + 2 {
        returned.send((Workspace::default(), anyhow::Ok(())))?;
    }
    let mut freed = 0;
    let planned = rayon::in_place_scope(|scope| {
        for folder in folders {
            let folder = dimension.folder(folder);
            for (&pos, removed) in removals {
                let Some(edit) =
                    RegionSource::open(&folder, pos)?.and_then(|source| source.without(removed))
                else {
                    continue;
                };
                freed += edit.freed();
                if mode == Mode::Report {
                    continue;
                }
                let (mut workspace, committed) = free.recv()?;
                committed?;
                edit.read(&mut workspace.region)?;
                let returned = returned.clone();
                scope.spawn(move |_| {
                    let committed = edit.commit(&workspace.region, &mut workspace.packed);
                    let _ = returned.send((workspace, committed));
                });
            }
        }
        anyhow::Ok(())
    });
    let mut failed = planned.err();
    for error in free.try_iter().filter_map(|(_, committed)| committed.err()) {
        if let Some(earlier) = failed.replace(error) {
            eprintln!("Error: {earlier:#}");
        }
    }
    if let Some(error) = failed {
        return Err(error);
    }
    if mode == Mode::Apply {
        for folder in folders {
            let folder = dimension.folder(folder);
            if folder.is_dir() {
                force_directory(&folder).with_context(|| folder.display().to_string())?;
            }
        }
    }
    Ok(freed)
}

fn remove_external_files(
    dimension: &Dimension,
    regions: &BTreeMap<RegionPos, RegionScan>,
    removals: &Removals,
    mode: Mode,
) -> anyhow::Result<u64> {
    let mut freed = 0;
    for name in FOLDERS {
        let folder = dimension.folder(name);
        let paths = entries(&folder)?;
        let files = unreferenced(&folder, paths, removals, |pos| {
            regions
                .get(&pos)
                .is_some_and(|region| region.damage.is_some())
        })?;
        freed += files.iter().map(|file| file.bytes).sum::<u64>();
        if mode == Mode::Report {
            continue;
        }
        for file in files {
            fs::remove_file(&file.path).with_context(|| file.path.display().to_string())?;
        }
    }
    Ok(freed)
}
