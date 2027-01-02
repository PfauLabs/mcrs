use std::mem;

use mcrs_minecraft_anvil::{
    ChunkStructures, ColumnTicks, StoredColumn, StoredSection, stored_column,
};
use mcrs_minecraft_chunk::voxel_palette::{BiomePalette, BlockPalette, VoxelId};
use mcrs_minecraft_chunk::{ChunkBlocks, section_states};
use mcrs_minecraft_heightmap::{HeightmapPredicates, build_column_heightmaps};
use mcrs_minecraft_volume::ColumnLayout;
use mcrs_voxel::{BlockPos, BlockStateId, ColumnPos, LocalPos, SectionPos};

use crate::ready_column::ReadyColumn;

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum DraftError {
    #[error("the block {0} is outside the column")]
    Block(BlockPos),
    #[error("the section {0} is outside the column")]
    Section(SectionPos),
    #[error("a write follows the copy of a ready column")]
    WriteAfterCopy,
    #[error("the copy of a ready column follows a write")]
    CopyAfterWrite,
}

enum Content {
    Air,
    Written,
    Ready(Box<StoredColumn>),
}

pub struct ColumnDraft {
    layout: ColumnLayout,
    column: ColumnPos,
    sections: Vec<Option<(BlockPalette, BiomePalette)>>,
    content: Content,
    error: Option<DraftError>,
}

impl ColumnDraft {
    #[must_use]
    pub fn new(layout: ColumnLayout) -> Self {
        Self {
            layout,
            column: ColumnPos::new(0, 0),
            sections: Vec::new(),
            content: Content::Air,
            error: None,
        }
    }

    #[must_use]
    pub fn layout(&self) -> ColumnLayout {
        self.layout
    }

    pub fn begin(&mut self, column: ColumnPos, biome: u8) {
        let air = BlockPalette::Homogeneous(VoxelId::from(BlockStateId::AIR));
        let biomes = BiomePalette::Homogeneous(biome);
        self.column = column;
        self.content = Content::Air;
        self.error = None;
        self.sections.clear();
        self.sections.extend(
            self.layout
                .section_ys()
                .map(|_| Some((air.clone(), biomes.clone()))),
        );
    }

    pub fn copy(&mut self, ready: &ReadyColumn) {
        match self.content {
            Content::Air | Content::Ready(_) => {
                self.content = Content::Ready(Box::new(ready.0.clone()));
            }
            Content::Written => self.refuse(DraftError::CopyAfterWrite),
        }
    }

    pub fn set_block(&mut self, at: BlockPos, state: BlockStateId) {
        if matches!(self.content, Content::Ready(_)) {
            return self.refuse(DraftError::WriteAfterCopy);
        }
        self.content = Content::Written;
        let index = self.layout.index_of(SectionPos::from(at).y);
        let section = index
            .filter(|_| ColumnPos::from(at) == self.column)
            .and_then(|index| self.sections.get_mut(index))
            .and_then(Option::as_mut);
        match section {
            Some((blocks, _)) => {
                blocks.set_local(LocalPos::from(at), VoxelId::from(state));
            }
            None => self.refuse(DraftError::Block(at)),
        }
    }

    pub fn set_section(&mut self, section_y: i32, blocks: BlockPalette, biomes: BiomePalette) {
        if matches!(self.content, Content::Ready(_)) {
            return self.refuse(DraftError::WriteAfterCopy);
        }
        self.content = Content::Written;
        let section = (self.layout.index_of(section_y)).and_then(|at| self.sections.get_mut(at));
        match section {
            Some(section) => *section = Some((blocks, biomes)),
            None => self.refuse(DraftError::Section(SectionPos::new(
                self.column.x,
                section_y,
                self.column.z,
            ))),
        }
    }

    pub fn finish(
        &mut self,
        state_count: usize,
        predicates: &HeightmapPredicates,
    ) -> Result<Box<StoredColumn>, DraftError> {
        let content = mem::replace(&mut self.content, Content::Air);
        if let Some(error) = self.error.take() {
            return Err(error);
        }
        Ok(match content {
            Content::Ready(ready) => ready,
            Content::Air | Content::Written => Box::new(self.store(state_count, predicates)),
        })
    }

    fn store(&mut self, state_count: usize, predicates: &HeightmapPredicates) -> StoredColumn {
        let heightmaps = build_column_heightmaps(&self.sections, self.layout, predicates);
        let sections = self
            .sections
            .drain(..)
            .flatten()
            .map(|(blocks, biomes)| {
                let blocks = ChunkBlocks::new(section_states(&blocks, state_count));
                StoredSection::new(blocks, biomes, None, None)
            })
            .collect();
        stored_column(
            self.layout.min_section_y(),
            sections,
            heightmaps,
            Vec::new(),
            ChunkStructures::default(),
            ColumnTicks::default(),
        )
    }

    fn refuse(&mut self, error: DraftError) {
        self.error.get_or_insert(error);
    }
}
