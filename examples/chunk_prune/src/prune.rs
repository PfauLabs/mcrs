use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::sync::mpsc;

use anyhow::Context;
use mcrs_atomic_file::force_directory;
use mcrs_minecraft_region_file::region_file_name;
use mcrs_voxel::{ColumnPos, RegionPos};

use crate::arguments::{Arguments, Mode};
use crate::chunk_mask::{ChunkMask, within_radius};
use crate::commit::{RegionSource, commit};
use crate::dimension::{Dimension, ENTITIES, POI, REGION, entries};
use crate::leftovers::unreferenced;
use crate::report::{Report, UntouchedRegion};
use crate::scan::{RegionScan, scan};

const FOLDERS: [&str; 3] = [ENTITIES, POI, REGION];

type Removals = BTreeMap<RegionPos, ChunkMask>;

pub fn prune(
    dimension: &Dimension,
    arguments: &Arguments,
    forced: &[ColumnPos],
) -> anyhow::Result<Report> {
    let mut scan = scan(dimension, arguments.max_ticks)?;
    for &pos in forced {
        if let Some(region) = scan.regions.get_mut(&RegionPos::from(pos))
            && region.present.contains(pos)
        {
            region.keep.insert(pos);
        }
    }
    let mut report = Report {
        dimension: dimension.name.clone(),
        mode: arguments.mode,
        regions: scan.regions.len(),
        chunks: scan
            .regions
            .values()
            .map(|region| region.present.count())
            .sum(),
        removed: 0,
        freed: 0,
        untouched: Vec::new(),
    };
    let mut untouched = BTreeSet::new();
    for (pos, damage) in scan.damaged {
        untouched.insert(pos);
        report.untouched.push(UntouchedRegion {
            path: dimension.folder(REGION).join(region_file_name(pos)),
            damage,
        });
    }
    keep_damaged_companions(
        dimension,
        &mut scan.regions,
        &mut report.untouched,
        &mut untouched,
    )?;
    let removals = removals(&scan.regions, arguments.radius);
    report.removed = removals.values().map(ChunkMask::count).sum();
    for folders in [&[ENTITIES, POI][..], &[REGION]] {
        report.freed += rewrite(dimension, folders, &removals, arguments.mode)?;
    }
    remove_external_files(dimension, &removals, &mut report, &untouched)?;
    Ok(report)
}

fn keep_damaged_companions(
    dimension: &Dimension,
    regions: &mut BTreeMap<RegionPos, RegionScan>,
    report: &mut Vec<UntouchedRegion>,
    untouched: &mut BTreeSet<RegionPos>,
) -> anyhow::Result<()> {
    for (&pos, region) in regions {
        if region.present.clone().without(&region.keep).is_empty() {
            continue;
        }
        for folder in [ENTITIES, POI] {
            let source = RegionSource::open(&dimension.folder(folder), pos)?;
            if let Some((path, damage)) = source.and_then(|source| source.damage()) {
                region.keep = region.present.clone();
                untouched.insert(pos);
                report.push(UntouchedRegion { path, damage });
                break;
            }
        }
    }
    Ok(())
}

fn removals(regions: &BTreeMap<RegionPos, RegionScan>, radius: u8) -> Removals {
    regions
        .iter()
        .filter_map(|(&pos, region)| {
            let candidates = region.present.clone().without(&region.keep);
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
        returned.send((Vec::new(), anyhow::Ok(())))?;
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
                let (mut packed, committed) = free.recv()?;
                committed?;
                edit.pack(&mut packed)?;
                let returned = returned.clone();
                scope.spawn(move |_| {
                    let committed = commit(&edit, &packed);
                    let _ = returned.send((packed, committed));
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
    removals: &Removals,
    report: &mut Report,
    untouched: &BTreeSet<RegionPos>,
) -> anyhow::Result<()> {
    for name in FOLDERS {
        let folder = dimension.folder(name);
        let paths = entries(&folder)?;
        let files = unreferenced(&folder, paths, removals, |pos| untouched.contains(&pos))?;
        report.freed += files.iter().map(|file| file.bytes).sum::<u64>();
        if report.mode == Mode::Report {
            continue;
        }
        for file in files {
            fs::remove_file(&file.path).with_context(|| file.path.display().to_string())?;
        }
    }
    Ok(())
}
