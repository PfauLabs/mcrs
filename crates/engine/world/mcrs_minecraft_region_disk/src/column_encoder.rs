use mcrs_minecraft_anvil::{
    Chunk, ChunkDecodeReport, ColumnTicks, Heightmaps, PaletteNames, SavedBlockTick,
    SavedFluidTick, Section, StoredColumn, write_chunk,
};
use mcrs_minecraft_biome_file::BiomeFile;
use mcrs_minecraft_block::definition::{BlockDefinitions, Blocks};
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_block_key::fluid_keys::Fluid;
use mcrs_minecraft_chunk::voxel_palette::BiomePalette;
use mcrs_minecraft_chunk::{
    BlockLight, ChunkBlocks, ColumnHeights, PalettedContainer, SkyLight, VoxelId,
};
use mcrs_minecraft_heightmap::ColumnHeightmapSet;
use mcrs_minecraft_region_file::{RecordCompression, RecordPayload, RegionErrorKind};
use mcrs_minecraft_registries::Registries;
use mcrs_minecraft_resource_id::Id;
use mcrs_voxel::{ColumnPos, SectionPos};
use rustc_hash::FxHashMap;

use crate::RegionDiskError;

#[derive(Clone)]
pub struct ColumnEncoder {
    pub(crate) blocks: Blocks,
    pub(crate) registries: Registries,
    pub(crate) compression: RecordCompression,
}

impl ColumnEncoder {
    pub fn encode(
        &self,
        key: ColumnPos,
        column: &StoredColumn,
    ) -> Result<RecordPayload, RegionDiskError> {
        let mut block_names = PaletteNames::<VoxelId>::new();
        let mut biome_names = PaletteNames::<u8>::new();
        let mut block_map = FxHashMap::default();
        let mut biome_map = FxHashMap::default();
        intern_blocks(column, &self.blocks, &mut block_names, &mut block_map)?;
        intern_biomes(column, &self.registries, &mut biome_names, &mut biome_map)?;
        let nbt = write_chunk(
            &chunk_of(key, column, &block_map, &biome_map)?,
            column.min_section_y,
            &block_names,
            &biome_names,
        )?;
        Ok(RecordPayload::compress(&nbt, self.compression).map_err(RegionErrorKind::Io)?)
    }
}

pub(crate) fn intern_blocks(
    column: &StoredColumn,
    definitions: &BlockDefinitions,
    names: &mut PaletteNames<VoxelId>,
    map: &mut FxHashMap<u16, VoxelId>,
) -> Result<(), RegionDiskError> {
    for section in &column.sections {
        let mut states = Vec::new();
        section.blocks.for_each_distinct(|state| states.push(state));
        for state in states {
            if map.contains_key(&state.number()) {
                continue;
            }
            let (name, properties) = definitions
                .properties_of(state.number())
                .ok_or(RegionDiskError::UnknownBlock(state.number()))?;
            let is_default = definitions
                .block(name.as_str())
                .is_some_and(|block| block.default_state_id.number() == state.number());
            let id = names
                .intern(
                    name.as_str(),
                    properties
                        .iter()
                        .filter(|_| !is_default)
                        .map(|(key, value)| (key.as_str(), value.as_str())),
                )
                .ok_or(RegionDiskError::UnknownBlock(state.number()))?;
            map.insert(state.number(), id);
        }
    }
    Ok(())
}

pub(crate) fn intern_biomes(
    column: &StoredColumn,
    registries: &Registries,
    names: &mut PaletteNames<u8>,
    map: &mut FxHashMap<u8, u8>,
) -> Result<(), RegionDiskError> {
    let biomes = registries
        .registry::<BiomeFile>()
        .ok_or(RegionDiskError::NoBiomes)?;
    for section in &column.sections {
        let mut values = Vec::new();
        section.biomes.for_each_distinct(|value| values.push(value));
        for value in values {
            if map.contains_key(&value) {
                continue;
            }
            let id = Id::checked(u16::from(value), biomes.len())
                .ok_or(RegionDiskError::UnknownBiome(value))?;
            let name = biomes
                .name(id)
                .ok_or(RegionDiskError::UnknownBiome(value))?;
            let id = names
                .intern(name.as_str(), [])
                .ok_or(RegionDiskError::UnknownBiome(value))?;
            map.insert(value, id);
        }
    }
    Ok(())
}

pub(crate) fn chunk_of(
    pos: ColumnPos,
    column: &StoredColumn,
    block_map: &FxHashMap<u16, VoxelId>,
    biome_map: &FxHashMap<u8, u8>,
) -> Result<Chunk, RegionDiskError> {
    let no_light = |light: Option<&BlockLight>| light.map(|light| light.0.to_nibbles());
    let sky_light = |light: Option<&SkyLight>| light.map(|light| light.0.to_nibbles());
    let sections = column
        .sections
        .iter()
        .enumerate()
        .map(|(index, section)| {
            let y = column.min_section_y + index as i32;
            Ok(Section {
                y: i8::try_from(y).map_err(|_| RegionDiskError::SectionY(y))?,
                block_states: Some(container_of(&section.blocks, block_map)?),
                biomes: Some(container_of_biomes(&section.biomes, biome_map)?),
                noise_biomes: None,
                block_light: no_light(section.block_light.as_ref()),
                sky_light: sky_light(section.sky_light.as_ref()),
            })
        })
        .collect::<Result<Vec<_>, RegionDiskError>>()?;
    let mut block_entities = column
        .block_entities
        .iter()
        .map(mcrs_minecraft_nbt_serde::to_nbt_compound)
        .collect::<Result<Vec<_>, _>>()?;
    block_entities.extend(column.unknown_block_entities.iter().cloned());
    let (block_ticks, fluid_ticks) = saved_ticks(&column.ticks)?;
    Ok(Chunk {
        pos,
        status: column.status,
        is_light_on: column.is_light_on,
        inhabited_time: column.inhabited_time,
        last_update: column.last_update,
        heightmaps: heightmaps_of(&column.heightmaps),
        block_entities,
        retrogen: column.retrogen.clone(),
        sections,
        fluid_ticks,
        block_ticks,
        structures: column.structures.clone(),
        post_processing: column.post_processing.clone(),
        upgrade_data: column.upgrade_data.clone(),
        blending_data: column.blending_data.clone(),
        decode_report: ChunkDecodeReport::default(),
    })
}

fn container_of(
    blocks: &ChunkBlocks,
    map: &FxHashMap<u16, VoxelId>,
) -> Result<PalettedContainer<VoxelId, { SectionPos::SIZE }>, RegionDiskError> {
    let mut distinct = Vec::new();
    blocks.for_each_distinct(|state| distinct.push(state));
    if let [only] = distinct[..] {
        let id = map
            .get(&only.number())
            .ok_or(RegionDiskError::UnknownBlock(only.number()))?;
        return Ok(PalettedContainer::Homogeneous(*id));
    }
    let mut cube = Box::new([[[VoxelId(0); SectionPos::SIZE]; SectionPos::SIZE]; SectionPos::SIZE]);
    for (y, plane) in cube.iter_mut().enumerate() {
        for (z, row) in plane.iter_mut().enumerate() {
            for (x, cell) in row.iter_mut().enumerate() {
                let state = blocks.get_cell(x, y, z).ok_or(RegionDiskError::Container)?;
                *cell = *map
                    .get(&state.number())
                    .ok_or(RegionDiskError::UnknownBlock(state.number()))?;
            }
        }
    }
    Ok(PalettedContainer::from_cube(cube))
}

fn container_of_biomes(
    biomes: &BiomePalette,
    map: &FxHashMap<u8, u8>,
) -> Result<PalettedContainer<u8, { SectionPos::SIZE }>, RegionDiskError> {
    let mut distinct = Vec::new();
    biomes.for_each_distinct(|value| distinct.push(value));
    if let [only] = distinct[..] {
        let id = map.get(&only).ok_or(RegionDiskError::UnknownBiome(only))?;
        return Ok(PalettedContainer::Homogeneous(*id));
    }
    let mut cube = Box::new([[[0u8; SectionPos::SIZE]; SectionPos::SIZE]; SectionPos::SIZE]);
    for (y, plane) in cube.iter_mut().enumerate() {
        for (z, row) in plane.iter_mut().enumerate() {
            for (x, cell) in row.iter_mut().enumerate() {
                let value = biomes.get_cell(x, y, z).ok_or(RegionDiskError::Container)?;
                *cell = *map
                    .get(&value)
                    .ok_or(RegionDiskError::UnknownBiome(value))?;
            }
        }
    }
    Ok(PalettedContainer::from_cube(cube))
}

fn saved_ticks(
    ticks: &ColumnTicks,
) -> Result<(Vec<SavedBlockTick>, Vec<SavedFluidTick>), RegionDiskError> {
    let mut blocks = Vec::with_capacity(ticks.block.len());
    for tick in &ticks.block {
        let block = Block::from_id(tick.kind)
            .ok_or(RegionDiskError::UnknownBlockTick(tick.kind.number()))?;
        blocks.push(SavedBlockTick {
            kind: block,
            pos: tick.pos,
            delay: tick.delay,
            priority: tick.priority as i32,
        });
    }
    let mut fluids = Vec::with_capacity(ticks.fluid.len());
    for tick in &ticks.fluid {
        let fluid = Fluid::from_id(tick.kind)
            .ok_or(RegionDiskError::UnknownFluidTick(tick.kind.number()))?;
        fluids.push(SavedFluidTick {
            kind: fluid,
            pos: tick.pos,
            delay: tick.delay,
            priority: tick.priority as i32,
        });
    }
    Ok((blocks, fluids))
}

pub(crate) fn heightmaps_of(maps: &ColumnHeightmapSet) -> Heightmaps {
    let longs = |heights: &ColumnHeights| {
        Some(
            heights
                .raw_longs()
                .iter()
                .map(|&long| long as i64)
                .collect::<Vec<_>>(),
        )
    };
    Heightmaps {
        world_surface: longs(&maps.surface.0),
        ocean_floor: longs(&maps.solid.0),
        motion_blocking: longs(&maps.motion.0),
        motion_blocking_no_leaves: longs(&maps.no_leaves.0),
        ..Heightmaps::default()
    }
}
