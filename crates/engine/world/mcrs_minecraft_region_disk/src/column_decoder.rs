use mcrs_minecraft_anvil::{
    Chunk, ChunkError, ColumnTicks, PaletteLookup, Properties, SavedBlockTick, SavedFluidTick,
    Section, StoredColumn, StoredSection, StoredTick, parse_chunk_in_slot,
};
use mcrs_minecraft_biome_file::BiomeFile;
use mcrs_minecraft_block::block_schema::PropertyValue;
use mcrs_minecraft_block::definition::{BlockDefinitions, Blocks};
use mcrs_minecraft_block_entity::{ColumnLoaded, JigsawFront, Loaded, SavedBlockEntity};
use mcrs_minecraft_chunk::{
    BlockLight, ChunkBlocks, ColumnHeights, PalettedContainer, SkyLight, VoxelId, VoxelPalette,
};
use mcrs_minecraft_chunk_key::chunk_status_keys::ChunkStatus;
use mcrs_minecraft_heightmap::{
    ColumnHeightmapSet, MotionHeightmap, NoLeavesHeightmap, SolidHeightmap, SurfaceHeightmap,
};
use mcrs_minecraft_nbt::NbtCompound;
use mcrs_minecraft_region_file::{RecordRead, RegionError, RegionErrorKind, StoredRecord};
use mcrs_minecraft_registries::{Registries, Registry};
use mcrs_minecraft_resource::{ResourceLocation, ResourceLocationBuf, rl};
use mcrs_minecraft_scheduled_tick::TickUrgency;
use mcrs_minecraft_volume::ColumnLayout;
use mcrs_voxel::{BlockPos, BlockStateId, ColumnPos, SectionPos};

use std::collections::BTreeMap;

use crate::RegionDiskError;
use crate::column_damage::ColumnDamage;

const SECTIONS_PER_COLUMN: i32 = 16;

#[derive(Clone)]
pub(crate) struct ColumnDecoder {
    pub(crate) layout: ColumnLayout,
    pub(crate) blocks: Blocks,
    pub(crate) registries: Registries,
}

pub(crate) fn decode_error(RegionError { path, kind }: RegionError<ChunkError>) -> RegionDiskError {
    match kind {
        RegionErrorKind::Io(source) => RegionError {
            path,
            kind: RegionErrorKind::Io(source),
        }
        .into(),
        damage => RegionDiskError::Damage(ColumnDamage::Record(damage)),
    }
}

impl ColumnDecoder {
    pub(crate) fn decode(
        &self,
        key: ColumnPos,
        record: &StoredRecord,
    ) -> Result<Option<RecordRead<Option<StoredColumn>>>, RegionDiskError> {
        let Some(biomes) = self.registries.registry::<BiomeFile>() else {
            return Err(RegionDiskError::NoBiomes);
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
        });
        let Some(read) = read.map_err(decode_error)? else {
            return Ok(None);
        };
        let value = (read.value.status == ChunkStatus::Full)
            .then(|| stored(read.value, self.layout, &self.blocks, absent_biome))
            .transpose()
            .map_err(|error| RegionDiskError::Damage(ColumnDamage::Content(Box::new(error))))?;
        Ok(Some(RecordRead {
            value,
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
    let voxels = VoxelPalette(blocks.unwrap_or(PalettedContainer::Homogeneous(VoxelId(0))));
    let state = |voxel: VoxelId| BlockStateId::checked(voxel.0, usize::MAX);
    let mut unknown = None;
    voxels.for_each_distinct(|voxel| {
        if state(voxel).is_none() {
            unknown = Some(voxel.0);
        }
    });
    if let Some(id) = unknown {
        return Err(RegionDiskError::UnknownBlock(id));
    }
    let states = voxels
        .0
        .map(|voxel| state(voxel).unwrap_or(BlockStateId::AIR));
    Ok(ChunkBlocks::new(VoxelPalette(states)))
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
    load_block_entities(&mut column, chunk.pos, chunk.block_entities, blocks);
    column.retrogen = chunk.retrogen;
    column.ticks = ticks;
    column.structures = chunk.structures;
    column.post_processing = chunk.post_processing;
    column.upgrade_data = chunk.upgrade_data;
    column.blending_data = chunk.blending_data;
    Ok(column)
}

fn load_block_entities(
    column: &mut StoredColumn,
    pos: ColumnPos,
    compounds: Vec<NbtCompound>,
    blocks: &Blocks,
) {
    let mut valid = BTreeMap::new();
    for compound in compounds {
        let mut outside = false;
        let ColumnLoaded {
            loaded: Loaded { entity, fault },
            moved_from,
        } = SavedBlockEntity::read_in_column(compound, pos, |at| {
            let Some(state) = column.block_state(pos, at) else {
                outside = true;
                return None;
            };
            let kind = blocks.state(state).block_entity?;
            Some((kind, jigsaw_front(blocks, state)))
        });
        let reason = if outside {
            Some("it is outside its dimension".to_owned())
        } else if let Some(error) = fault {
            Some(error.to_string())
        } else {
            entity
                .modelled()
                .filter(|entry| entry.has_unread_block_state(blocks))
                .map(|_| "`blockState` has a value that does not read".to_owned())
        };
        if reason.is_some() || moved_from.is_some() {
            let outcome = match reason {
                Some(_) => entity.fault_outcome(),
                None => "it moved into its column",
            };
            tracing::warn!(
                id = entity.saved().get_str("id").as_deref(),
                position = ?entity.position(),
                ?moved_from,
                reason,
                "a block entity did not load as it was saved: {outcome}"
            );
        }
        if let Some(at) = entity.position().filter(|_| !entity.is_opaque()) {
            let index = *valid
                .entry((at.x, at.y, at.z))
                .or_insert(column.block_entities.len());
            if let Some(held) = column.block_entities.get_mut(index) {
                let earlier = std::mem::replace(held, entity);
                tracing::warn!(
                    id = earlier.saved().get_str("id").as_deref(),
                    position = ?at,
                    "two block entities have one position and the earlier one is lost"
                );
                continue;
            }
        }
        column.block_entities.push(entity);
    }
}

fn jigsaw_front(blocks: &Blocks, state: BlockStateId) -> JigsawFront {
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
