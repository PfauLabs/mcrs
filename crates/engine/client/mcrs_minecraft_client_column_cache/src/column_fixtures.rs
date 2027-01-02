use mcrs_minecraft_chunk::{PalettedContainer, VoxelId};
use mcrs_minecraft_protocol::Encode;
use mcrs_minecraft_protocol_clientbound::chunk::{
    CellKind, ChunkSection, LightChunk, SectionDirectBits, encode_section,
};
use mcrs_minecraft_volume::{BiomeVolume, BlockVolume, LightVolume};
use mcrs_voxel::{BlockPos, BlockStateId, ColumnPos, SectionPos};

use crate::column_change::ColumnChange;
use crate::column_store::ColumnStore;
use mcrs_minecraft_client_column::{AIR, Column, Section};
use mcrs_minecraft_volume::ColumnLayout;

pub(crate) fn state(number: u16) -> BlockStateId {
    BlockStateId::checked(number, 1 << 16).expect("every u16 names a state")
}

pub(crate) fn block(store: &impl BlockVolume, x: i32, y: i32, z: i32) -> BlockStateId {
    store.block(BlockPos::new(x, y, z)).unwrap_or(AIR)
}

pub(crate) fn light(store: &impl LightVolume, x: i32, y: i32, z: i32) -> u8 {
    store.light(BlockPos::new(x, y, z)).unwrap_or(open_sky())
}

pub(crate) fn open_sky() -> u8 {
    Column::unlit(0, Vec::new()).light(1, 0)
}

pub(crate) fn biome(
    store: &impl BiomeVolume,
    sx: i32,
    sy: i32,
    sz: i32,
    cell: (i32, i32, i32),
) -> u16 {
    let size = SectionPos::SIZE as i32;
    let at = BlockPos::new(sx * size + cell.0, sy * size + cell.1, sz * size + cell.2);
    store.biome_at(at).unwrap_or(0)
}

pub(crate) const EXTENT: ColumnLayout = ColumnLayout::new(-1, 2).expect("a column extent");

pub(crate) fn encoded<T: Encode>(value: &T) -> Vec<u8> {
    let mut bytes = Vec::new();
    value.encode(&mut bytes).expect("encode");
    bytes
}

pub(crate) const BLOCK_STATE_COUNT: usize = 40_000;
pub(crate) const BIOME_REGISTRY_LEN: usize = 16;

pub(crate) fn written(section: &ChunkSection) -> Vec<u8> {
    let mut bytes = Vec::new();
    encode_section(
        &section.blocks,
        &section.biomes,
        SectionDirectBits::of_block_states_and_biomes(BLOCK_STATE_COUNT, BIOME_REGISTRY_LEN),
        |_| CellKind::Block,
        &mut bytes,
    )
    .expect("write section");
    bytes
}

pub(crate) fn air_section() -> ChunkSection {
    ChunkSection {
        blocks: PalettedContainer::Homogeneous(VoxelId(0)),
        biomes: PalettedContainer::Homogeneous(3),
    }
}

pub(crate) fn air_column_section(biome: u8) -> Section {
    Section {
        biomes: PalettedContainer::Homogeneous(biome),
        blocks: None,
    }
}

pub(crate) fn air_column() -> Column {
    Column::unlit(
        EXTENT.min_section_y(),
        vec![air_column_section(0); EXTENT.sections().get() as usize],
    )
}

pub(crate) fn section_of_states(ids: &[u32]) -> ChunkSection {
    let cells: Vec<VoxelId> = ids.iter().map(|&id| VoxelId(id as u16)).collect();
    ChunkSection {
        blocks: PalettedContainer::from_cells(&cells).unwrap(),
        biomes: PalettedContainer::Homogeneous(3),
    }
}

pub(crate) fn one_lit_cell(cell: usize, level: u8) -> LightChunk {
    let mut nibbles = [0u8; 2048];
    nibbles[cell / 2] = level << ((cell % 2) * 4);
    LightChunk::new(nibbles)
}

pub(crate) fn drained(store: &mut ColumnStore) -> Vec<ColumnChange> {
    let mut changes = Vec::new();
    store.drain_changes(&mut changes);
    changes
}

pub(crate) fn observed(change: &ColumnChange) -> (&'static str, ColumnPos, Vec<i32>) {
    match change {
        ColumnChange::Arrived(pos, _) => ("arrived", *pos, Vec::new()),
        ColumnChange::Departed(pos, _) => ("departed", *pos, Vec::new()),
        ColumnChange::Rebiomed(pos) => ("rebiomed", *pos, Vec::new()),
        ColumnChange::Relit(pos, rows) => ("relit", *pos, rows.clone()),
        ColumnChange::Filled(at) => ("filled", ColumnPos::from(*at), Vec::new()),
        ColumnChange::Reblocked(at, _) => ("reblocked", ColumnPos::from(*at), Vec::new()),
        ColumnChange::Signed(at) => ("signed", ColumnPos::from(*at), Vec::new()),
    }
}
