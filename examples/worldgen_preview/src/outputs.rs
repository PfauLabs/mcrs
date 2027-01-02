use mcrs_minecraft_anvil::ChunkDecodeReport;
use mcrs_minecraft_anvil::ChunkStructures;
use mcrs_minecraft_anvil::UpgradeData;
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::Path;

use anyhow::{Context, bail};
use glam::{IVec3, UVec3};
use mcrs_minecraft_anvil::{Chunk, Heightmaps, PaletteNames, Section, write_chunk};
use mcrs_minecraft_chunk::{ColumnHeights, VoxelId};
use mcrs_minecraft_heightmap::build_column_heightmaps;
use mcrs_minecraft_noise::sample_grid::{GridStep, SampleGrid};
use mcrs_minecraft_region_file::{
    RecordCompression, RecordPayload, RegionFile, SynchronousWrites, region_file_name,
};
use mcrs_minecraft_volume::ColumnLayout;
use mcrs_minecraft_worldgen_density::program::Workspace;
use mcrs_minecraft_worldgen_density_function::{
    CONTINENTS, DEPTH, EROSION, RIDGES, TEMPERATURE, VEGETATION,
};
use mcrs_minecraft_worldgen_staging::FilledSnapshot;
use mcrs_voxel::ColumnPos;
use mcrs_voxel::RegionPos;
use serde::Serialize;

use crate::game_data::GameData;

#[derive(Serialize)]
struct Signals {
    temperature: Vec<f64>,
    vegetation: Vec<f64>,
    continentalness: Vec<f64>,
    erosion: Vec<f64>,
    depth: Vec<f64>,
    weirdness: Vec<f64>,
}

#[derive(Serialize)]
struct ClimateFile {
    x0: i32,
    z0: i32,
    step: i32,
    nx: i32,
    nz: i32,
    signals: Signals,
}

pub struct ClimateGrid {
    pub x0: i32,
    pub z0: i32,
    pub step: i32,
    pub nx: i32,
    pub nz: i32,
}

struct Names {
    blocks: PaletteNames<VoxelId>,
    biomes: PaletteNames<u8>,
    block_ids: HashMap<u16, VoxelId>,
    biome_ids: HashMap<u8, u8>,
}

impl Names {
    fn block(&mut self, data: &GameData, state: VoxelId) -> anyhow::Result<()> {
        if self.block_ids.contains_key(&state.0) {
            return Ok(());
        }
        let definitions = &data.blocks.0;
        let (name, properties) = definitions
            .properties_of(state.0)
            .with_context(|| format!("block state {} is unknown", state.0))?;
        let is_default = definitions
            .block(name.as_str())
            .is_some_and(|block| block.default_state_id.number() == state.0);
        let id = self
            .blocks
            .intern(
                name.as_str(),
                properties
                    .iter()
                    .filter(|_| !is_default)
                    .map(|(key, value)| (key.as_str(), value.as_str())),
            )
            .with_context(|| format!("block state {} has no palette entry", state.0))?;
        self.block_ids.insert(state.0, id);
        Ok(())
    }

    fn biome(&mut self, data: &GameData, biome: u8) -> anyhow::Result<()> {
        if self.biome_ids.contains_key(&biome) {
            return Ok(());
        }
        let name = data
            .biome_names
            .get(usize::from(biome))
            .with_context(|| format!("biome {biome} is unknown"))?;
        let id = self
            .biomes
            .intern(name.as_str(), [])
            .with_context(|| format!("biome {name} has no palette entry"))?;
        self.biome_ids.insert(biome, id);
        Ok(())
    }
}

fn chunk_of(
    data: &GameData,
    names: &mut Names,
    pos: ColumnPos,
    snapshot: &FilledSnapshot,
    rows: &std::ops::Range<i32>,
) -> anyhow::Result<Chunk> {
    let bottom = snapshot.layout.min_section_y();
    let mut sections = Vec::new();
    for y in rows.clone() {
        let (blocks, biomes) = y
            .checked_sub(bottom)
            .and_then(|slot| usize::try_from(slot).ok())
            .and_then(|slot| snapshot.sections.get(slot))
            .and_then(Option::as_ref)
            .context("a section of the dimension is not generated")?;
        let mut failure = None;
        blocks.for_each_counted(|state, _| {
            failure = failure.take().or_else(|| names.block(data, state).err());
        });
        biomes.for_each_counted(|biome, _| {
            failure = failure.take().or_else(|| names.biome(data, biome).err());
        });
        if let Some(error) = failure {
            return Err(error);
        }
        let block = |state: VoxelId| names.block_ids.get(&state.0).copied().unwrap_or(VoxelId(0));
        let biome = |value: u8| names.biome_ids.get(&value).copied().unwrap_or_default();
        sections.push(Section {
            y: i8::try_from(y).context("a section lies outside the anvil range")?,
            block_states: Some(blocks.map(block)),
            biomes: Some(biomes.map(biome)),
            noise_biomes: None,
            block_light: None,
            sky_light: None,
        });
    }
    let first = usize::try_from(rows.start - bottom)?;
    let kept = snapshot
        .sections
        .get(first..first + rows.len())
        .context("a section of the dimension is not generated")?;
    let layout = ColumnLayout::new(rows.start, u32::try_from(rows.len())?)
        .context("the dimension rows give no column extent")?;
    let maps = build_column_heightmaps(kept, layout, &data.terrain.predicates);
    let longs = |heights: &ColumnHeights| {
        Some(
            heights
                .raw_longs()
                .iter()
                .map(|&long| long.cast_signed())
                .collect::<Vec<_>>(),
        )
    };
    let block_entities = snapshot
        .block_entities
        .iter()
        .filter(|entity| {
            entity
                .position()
                .is_some_and(|at| rows.contains(&(at.y >> 4)))
        })
        .map(|entity| entity.saved().clone())
        .collect();
    Ok(Chunk {
        pos,
        status: mcrs_minecraft_chunk_key::chunk_status_keys::ChunkStatus::Full,
        is_light_on: false,
        inhabited_time: 0,
        last_update: 0,
        heightmaps: Heightmaps {
            world_surface: longs(&maps.surface.0),
            ocean_floor: longs(&maps.solid.0),
            motion_blocking: longs(&maps.motion.0),
            motion_blocking_no_leaves: longs(&maps.no_leaves.0),
            ..Heightmaps::default()
        },
        block_entities,
        retrogen: None,
        post_processing: Vec::new(),
        upgrade_data: UpgradeData::default(),
        blending_data: None,
        sections,
        fluid_ticks: Vec::new(),
        block_ticks: Vec::new(),
        structures: ChunkStructures::default(),
        decode_report: ChunkDecodeReport::default(),
    })
}

pub fn write_world(
    data: &GameData,
    columns: &BTreeMap<ColumnPos, FilledSnapshot>,
    world: &Path,
) -> anyhow::Result<()> {
    let directory = world.join("region");
    fs::create_dir_all(&directory).with_context(|| directory.display().to_string())?;
    let bottom = data.min_y >> 4;
    let rows = bottom..bottom + (data.height >> 4).cast_signed();
    let mut regions: BTreeMap<RegionPos, Vec<(ColumnPos, &FilledSnapshot)>> = BTreeMap::new();
    for (pos, snapshot) in columns {
        regions
            .entry(RegionPos::from(*pos))
            .or_default()
            .push((*pos, snapshot));
    }
    for (at, members) in regions {
        let path = directory.join(region_file_name(at));
        let mut names = Names {
            blocks: PaletteNames::new(),
            biomes: PaletteNames::new(),
            block_ids: HashMap::new(),
            biome_ids: HashMap::new(),
        };
        let mut records = Vec::with_capacity(members.len());
        for (pos, snapshot) in members {
            let chunk = chunk_of(data, &mut names, pos, snapshot, &rows)
                .with_context(|| format!("column {},{}", pos.x, pos.z))?;
            let bytes = write_chunk(&chunk, rows.start, &names.blocks, &names.biomes)
                .with_context(|| format!("column {},{}", pos.x, pos.z))?;
            records.push((
                pos,
                RecordPayload::compress(&bytes, RecordCompression::Zlib)?,
            ));
        }
        let mut region = if path.is_file() {
            RegionFile::open(&path)?
        } else {
            RegionFile::create(at, &path)
        };
        for (pos, payload) in &records {
            region.write_record(*pos, payload, SynchronousWrites::Off)?;
        }
    }
    Ok(())
}

pub fn write_climate(data: &GameData, grid: &ClimateGrid, file: &Path) -> anyhow::Result<()> {
    let router = &data.terrain.terrain.router;
    let indices = [TEMPERATURE, VEGETATION, CONTINENTS, EROSION, DEPTH, RIDGES];
    let Some(step) = GridStep::of(IVec3::splat(grid.step)) else {
        bail!("the climate step {} is not positive", grid.step);
    };
    let volume = SampleGrid::new(
        UVec3::new(grid.nx as u32, 1, grid.nz as u32),
        IVec3::new(grid.x0, router.sea_level, grid.z0),
        step,
    );
    let points = volume.point_count();
    if points == 0 {
        bail!("the climate grid {}x{} has no point", grid.nx, grid.nz);
    }
    let mut values = vec![0.0f32; indices.len() * points];
    router.fill_roots(&mut Workspace::new(), &volume, &indices, &mut values);
    let mut rows = values.chunks(points).map(|row| {
        row.iter()
            .map(|value| (f64::from(*value) * 1e4).round() / 1e4)
            .collect::<Vec<f64>>()
    });
    let mut next = || rows.next().unwrap_or_default();
    let document = ClimateFile {
        x0: grid.x0,
        z0: grid.z0,
        step: grid.step,
        nx: grid.nx,
        nz: grid.nz,
        signals: Signals {
            temperature: next(),
            vegetation: next(),
            continentalness: next(),
            erosion: next(),
            depth: next(),
            weirdness: next(),
        },
    };
    let text = serde_json::to_string(&document)?;
    if let Some(parent) = file.parent() {
        fs::create_dir_all(parent).with_context(|| parent.display().to_string())?;
    }
    fs::write(file, text).with_context(|| file.display().to_string())
}
