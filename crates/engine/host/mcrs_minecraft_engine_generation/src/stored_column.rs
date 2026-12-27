use mcrs_minecraft_anvil::{ChunkStructures, ColumnTicks, StoredColumn, StoredSection};
use mcrs_minecraft_block_entity::SavedBlockEntity;
use mcrs_minecraft_chunk_key::chunk_status_keys::ChunkStatus;
use mcrs_minecraft_heightmap::ColumnHeightmapSet;

#[must_use]
pub fn stored_column(
    min_section_y: i32,
    sections: Vec<StoredSection>,
    heightmaps: ColumnHeightmapSet,
    mut block_entities: Vec<SavedBlockEntity>,
    structures: ChunkStructures,
    ticks: ColumnTicks,
) -> StoredColumn {
    let mut column = StoredColumn::new(ChunkStatus::Full, min_section_y, heightmaps);
    column.sections = sections;
    block_entities
        .iter_mut()
        .for_each(SavedBlockEntity::release);
    column.block_entities = block_entities;
    column.structures = structures;
    column.ticks = ticks;
    column
}
