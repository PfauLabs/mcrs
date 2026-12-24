use mcrs_minecraft_anvil::{
    Chunk, ChunkError, ColumnTicks, PaletteLookup, Properties, SavedBlockTick, SavedFluidTick,
    Section, StoredColumn, StoredSection, StoredTick, parse_chunk_in_slot,
};
use mcrs_minecraft_biome_file::BiomeFile;
use mcrs_minecraft_block::block_schema::PropertyValue;
use mcrs_minecraft_block::definition::{BlockDefinitions, Blocks};
use mcrs_minecraft_block_entity::{GeneratedBlockEntity, JigsawFront, apply_load_defaults};
use mcrs_minecraft_block_key::block_entity_type_keys::BlockEntityType;
use mcrs_minecraft_chunk::{
    BlockLight, ChunkBlocks, ColumnHeights, PalettedContainer, SkyLight, VoxelId, VoxelPalette,
};
use mcrs_minecraft_chunk_key::chunk_status_keys::ChunkStatus;
use mcrs_minecraft_heightmap::{
    ColumnHeightmapSet, MotionHeightmap, NoLeavesHeightmap, SolidHeightmap, SurfaceHeightmap,
};
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_region_file::{MethodRecovery, RegionError, RegionErrorKind, StoredRecord};
use mcrs_minecraft_registries::{Registries, Registry};
use mcrs_minecraft_resource::{ResourceLocation, ResourceLocationBuf, rl};
use mcrs_minecraft_scheduled_tick::TickUrgency;
use mcrs_minecraft_volume::ColumnLayout;
use mcrs_voxel::{BlockPos, BlockStateId, ColumnPos, LocalPos, SectionPos};

use crate::RegionDiskError;
use crate::column_damage::ColumnDamage;

const SECTIONS_PER_COLUMN: i32 = 16;

#[derive(Clone)]
pub struct ColumnDecoder {
    pub(crate) layout: ColumnLayout,
    pub(crate) blocks: Blocks,
    pub(crate) registries: Registries,
}

pub struct DecodedColumn(pub(crate) Result<Option<SavedRecord>, DecodeFailure>);

pub(crate) struct SavedRecord {
    pub(crate) full: Option<StoredColumn>,
    pub(crate) recovery: Option<MethodRecovery>,
}

pub(crate) enum DecodeFailure {
    Access(RegionDiskError),
    Damage(ColumnDamage),
}

impl From<RegionError> for DecodeFailure {
    fn from(RegionError { path, kind }: RegionError) -> Self {
        RegionError {
            path,
            kind: kind.widen::<ChunkError>(),
        }
        .into()
    }
}

impl From<RegionError<ChunkError>> for DecodeFailure {
    fn from(RegionError { path, kind }: RegionError<ChunkError>) -> Self {
        match kind {
            RegionErrorKind::Io(source) => {
                let kind = RegionErrorKind::Io(source);
                Self::Access(RegionError { path, kind }.into())
            }
            damage => Self::Damage(ColumnDamage::Record(damage)),
        }
    }
}

impl ColumnDecoder {
    pub fn decode(&self, key: ColumnPos, record: &StoredRecord) -> DecodedColumn {
        DecodedColumn(self.saved_record(key, record))
    }

    fn saved_record(
        &self,
        key: ColumnPos,
        record: &StoredRecord,
    ) -> Result<Option<SavedRecord>, DecodeFailure> {
        let Some(biomes) = self.registries.registry::<BiomeFile>() else {
            return Err(DecodeFailure::Access(RegionDiskError::NoBiomes));
        };
        let absent_biome = biomes
            .by_name(rl!("minecraft:plains"))
            .and_then(|id| id.narrow().ok())
            .unwrap_or_default();
        let is_structure = |id: ResourceLocation<'_>| {
            self.registries
                .id_of(rl!("minecraft:worldgen/structure"), id)
                .is_some()
        };
        let read = record.decode(|nbt| {
            let mut blocks = CorpusBlockStates(&self.blocks);
            let mut biomes = RegistryBiomes(biomes);
            parse_chunk_in_slot(key, nbt, &mut blocks, &mut biomes, is_structure)
        })?;
        let Some(read) = read else {
            return Ok(None);
        };
        let full = (read.value.status == ChunkStatus::Full)
            .then(|| stored(read.value, self.layout, &self.blocks, absent_biome))
            .transpose()
            .map_err(|error| DecodeFailure::Damage(ColumnDamage::Content(Box::new(error))))?;
        Ok(Some(SavedRecord {
            full,
            recovery: read.recovery,
        }))
    }
}

pub struct CorpusBlockStates<'a>(pub &'a BlockDefinitions);

impl PaletteLookup<VoxelId> for CorpusBlockStates<'_> {
    fn resolve(&mut self, name: &str, properties: Properties<'_>) -> Option<VoxelId> {
        let block = self.0.block(name)?;
        let mut id = block.default_state_id;
        for (property, text) in properties.iter() {
            id = block.with_text(id, property, text)?;
        }
        Some(VoxelId::from(id))
    }
}

pub struct RegistryBiomes<'a>(pub &'a Registry<BiomeFile>);

impl PaletteLookup<u8> for RegistryBiomes<'_> {
    fn resolve(&mut self, name: &str, _properties: Properties<'_>) -> Option<u8> {
        let name = ResourceLocationBuf::read(name).ok()?;
        self.0.by_name(&name).and_then(|id| id.narrow().ok())
    }
}

fn stored_blocks(
    blocks: Option<PalettedContainer<VoxelId, { SectionPos::SIZE }>>,
) -> Result<ChunkBlocks, RegionDiskError> {
    let container = blocks.unwrap_or(PalettedContainer::Homogeneous(VoxelId(0)));
    let state = |voxel: VoxelId| {
        BlockStateId::checked(voxel.0, usize::MAX).ok_or(RegionDiskError::UnknownBlock(voxel.0))
    };
    if let PalettedContainer::Homogeneous(voxel) = container {
        return Ok(ChunkBlocks::new(VoxelPalette::homogeneous(state(voxel)?)));
    }
    let mut cells = Vec::with_capacity(LocalPos::COUNT);
    for y in 0..SectionPos::SIZE {
        for z in 0..SectionPos::SIZE {
            for x in 0..SectionPos::SIZE {
                let voxel = container.get(x, y, z).ok_or(RegionDiskError::Container)?;
                cells.push(state(voxel)?);
            }
        }
    }
    Ok(ChunkBlocks::new(
        VoxelPalette::from_cells(&cells).ok_or(RegionDiskError::Container)?,
    ))
}

pub(crate) fn stored(
    chunk: Chunk,
    layout: ColumnLayout,
    blocks: &Blocks,
    absent_biome: u8,
) -> Result<StoredColumn, RegionDiskError> {
    if !chunk.decode_report.is_clean() {
        tracing::warn!(
            column = ?chunk.pos,
            report = ?chunk.decode_report,
            "entries of the column did not decode and are dropped from its next write"
        );
    }
    let ticks = ticks_of(chunk.block_ticks, chunk.fluid_ticks);
    let mut sections = chunk.sections;
    sections.retain(|section| section.block_states.is_some());
    sections.sort_by_key(|section| section.y);
    let min_section_y = sections.first().map_or(0, |section| i32::from(section.y));
    let subsequent_y = sections.last().map_or(0, |section| i32::from(section.y)) + 1;
    let height = u32::try_from((subsequent_y - min_section_y).max(0) * SECTIONS_PER_COLUMN)
        .unwrap_or_default();
    let base = min_section_y * SECTIONS_PER_COLUMN;
    let heights = |raw: &Option<Vec<i64>>| {
        raw.as_deref()
            .and_then(|raw| ColumnHeights::from_raw(height, base, raw))
            .ok_or(RegionDiskError::MissingHeightmaps)
    };
    let saved_heightmaps = ColumnHeightmapSet {
        surface: SurfaceHeightmap(heights(&chunk.heightmaps.world_surface)?),
        solid: SolidHeightmap(heights(&chunk.heightmaps.ocean_floor)?),
        motion: MotionHeightmap(heights(&chunk.heightmaps.motion_blocking)?),
        no_leaves: NoLeavesHeightmap(heights(&chunk.heightmaps.motion_blocking_no_leaves)?),
    };
    let mut heightmaps = ColumnHeightmapSet::new(layout);
    heightmaps.raise_to(&saved_heightmaps);
    let mut column = StoredColumn::new(chunk.status, layout.min_section_y(), heightmaps);
    column.is_light_on = chunk.is_light_on;
    column.inhabited_time = chunk.inhabited_time;
    column.last_update = chunk.last_update;
    column.sections = dense_sections(sections, layout, absent_biome)?;
    for mut compound in chunk.block_entities {
        let Some(kind) = compound.get_string("id").and_then(BlockEntityType::read) else {
            column.unknown_block_entities.push(compound);
            continue;
        };
        let front = jigsaw_front(&column, chunk.pos, blocks, &compound);
        apply_load_defaults(kind, &mut compound, front);
        if GeneratedBlockEntity::kind_of(kind.as_static_str()).is_some() {
            column
                .block_entities
                .push(GeneratedBlockEntity::from_compound(&compound)?);
        } else {
            column.unknown_block_entities.push(compound);
        }
    }
    column.retrogen = chunk.retrogen;
    column.ticks = ticks;
    column.structures = chunk.structures;
    column.post_processing = chunk.post_processing;
    column.upgrade_data = chunk.upgrade_data;
    column.blending_data = chunk.blending_data;
    Ok(column)
}

fn jigsaw_front(
    column: &StoredColumn,
    pos: ColumnPos,
    blocks: &Blocks,
    compound: &NbtCompound,
) -> JigsawFront {
    let (Some(x), Some(y), Some(z)) = (
        compound.get_int("x"),
        compound.get_int("y"),
        compound.get_int("z"),
    ) else {
        return JigsawFront::default();
    };
    let Some(state) = column.block_state(pos, BlockPos::new(x, y, z)) else {
        return JigsawFront::default();
    };
    match blocks
        .owner(state)
        .and_then(|block| block.value_of(state, "orientation"))
    {
        Some(PropertyValue::Str(orientation)) => JigsawFront::of_orientation(orientation),
        _ => JigsawFront::default(),
    }
}

fn dense_sections(
    sections: Vec<Section>,
    layout: ColumnLayout,
    absent_biome: u8,
) -> Result<Vec<StoredSection>, RegionDiskError> {
    let mut sections = sections.into_iter().peekable();
    layout
        .section_ys()
        .map(|y| {
            while sections
                .next_if(|section| i32::from(section.y) < y)
                .is_some()
            {}
            let section = sections.next_if(|section| i32::from(section.y) == y);
            let Some(section) = section else {
                return Ok(StoredSection::new(
                    stored_blocks(None)?,
                    VoxelPalette::homogeneous(absent_biome),
                    None,
                    None,
                ));
            };
            Ok(StoredSection::new(
                stored_blocks(section.block_states)?,
                VoxelPalette(
                    section
                        .biomes
                        .unwrap_or(PalettedContainer::Homogeneous(absent_biome)),
                ),
                section.block_light.map(|light| {
                    BlockLight(mcrs_minecraft_chunk::LightStorage::from_nibbles(&light))
                }),
                section.sky_light.map(|light| {
                    SkyLight(mcrs_minecraft_chunk::LightStorage::from_nibbles(&light))
                }),
            ))
        })
        .collect()
}

fn ticks_of(block: Vec<SavedBlockTick>, fluid: Vec<SavedFluidTick>) -> ColumnTicks {
    fn stored_tick<T>(pos: BlockPos, kind: T, delay: i32, priority: i32) -> StoredTick<T> {
        StoredTick::new(pos, kind, delay, TickUrgency::from_saved(priority))
    }
    ColumnTicks::new(
        block
            .into_iter()
            .map(|tick| stored_tick(tick.pos, tick.kind.id(), tick.delay, tick.priority))
            .collect(),
        fluid
            .into_iter()
            .map(|tick| stored_tick(tick.pos, tick.kind.id(), tick.delay, tick.priority))
            .collect(),
    )
}
