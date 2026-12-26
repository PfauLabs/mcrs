use mcrs_minecraft_block_entity::GeneratedBlockEntity;
use mcrs_minecraft_chunk::ChunkBlocks;
use mcrs_minecraft_chunk::voxel_palette::BiomePalette;
use mcrs_minecraft_chunk::{BlockLight, SkyLight};
use mcrs_minecraft_chunk_key::chunk_status_keys::ChunkStatus;
use mcrs_minecraft_heightmap::ColumnHeightmapSet;
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_voxel::{BlockPos, BlockStateId, ColumnPos, LocalPos, SectionPos};

use crate::column_ticks::ColumnTicks;
use crate::record::{BlendingData, UpgradeData};
use crate::retrogen::RetroGen;
use crate::structures::ChunkStructures;

#[derive(Clone, Debug)]
pub struct StoredColumn {
    pub status: ChunkStatus,
    pub is_light_on: bool,
    pub inhabited_time: i64,
    pub last_update: i64,
    pub min_section_y: i32,
    pub sections: Vec<StoredSection>,
    pub block_entities: Vec<GeneratedBlockEntity>,
    pub unknown_block_entities: Vec<NbtCompound>,
    pub heightmaps: ColumnHeightmapSet,
    pub retrogen: Option<RetroGen>,
    pub structures: ChunkStructures,
    pub post_processing: Vec<Vec<i16>>,
    pub upgrade_data: UpgradeData,
    pub blending_data: Option<BlendingData>,
    pub ticks: ColumnTicks,
}

impl StoredColumn {
    #[must_use]
    pub fn new(status: ChunkStatus, min_section_y: i32, heightmaps: ColumnHeightmapSet) -> Self {
        Self {
            status,
            is_light_on: false,
            inhabited_time: 0,
            last_update: 0,
            min_section_y,
            sections: Vec::new(),
            block_entities: Vec::new(),
            unknown_block_entities: Vec::new(),
            heightmaps,
            retrogen: None,
            structures: ChunkStructures::default(),
            post_processing: Vec::new(),
            upgrade_data: UpgradeData::default(),
            blending_data: None,
            ticks: ColumnTicks::default(),
        }
    }

    #[must_use]
    pub fn block_state(&self, column: ColumnPos, pos: BlockPos) -> Option<BlockStateId> {
        if ColumnPos::from(pos) != column {
            return None;
        }
        let row = (pos.y >> SectionPos::BITS).checked_sub(self.min_section_y)?;
        let section = self.sections.get(usize::try_from(row).ok()?)?;
        Some(section.blocks.0.get(LocalPos::from(pos)))
    }

    #[must_use]
    pub fn is_lit(&self) -> bool {
        self.sections
            .iter()
            .any(|section| section.block_light.is_some() || section.sky_light.is_some())
    }
}

#[derive(Clone, Debug)]
pub struct StoredSection {
    pub blocks: ChunkBlocks,
    pub biomes: BiomePalette,
    pub block_light: Option<BlockLight>,
    pub sky_light: Option<SkyLight>,
}

impl StoredSection {
    #[must_use]
    pub fn new(
        blocks: ChunkBlocks,
        biomes: BiomePalette,
        block_light: Option<BlockLight>,
        sky_light: Option<SkyLight>,
    ) -> Self {
        Self {
            blocks,
            biomes,
            block_light,
            sky_light,
        }
    }
}

#[must_use]
pub fn stored_column(
    min_section_y: i32,
    sections: Vec<StoredSection>,
    heightmaps: ColumnHeightmapSet,
    block_entities: Vec<GeneratedBlockEntity>,
    structures: ChunkStructures,
    ticks: ColumnTicks,
) -> StoredColumn {
    let mut column = StoredColumn::new(ChunkStatus::Full, min_section_y, heightmaps);
    column.sections = sections;
    column.block_entities = block_entities;
    column.structures = structures;
    column.ticks = ticks;
    column
}
