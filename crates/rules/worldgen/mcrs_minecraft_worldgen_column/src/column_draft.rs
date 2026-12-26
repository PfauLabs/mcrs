use mcrs_minecraft_chunk::voxel_palette::{BiomePalette, BlockPalette, VoxelId};
use mcrs_minecraft_volume::ColumnLayout;
use mcrs_voxel::{BlockPos, BlockStateId, ColumnPos, LocalPos, SectionPos};

pub type DraftSection = Option<(BlockPalette, BiomePalette)>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum OutsideColumn {
    #[error("the block {0} is outside the column")]
    Block(BlockPos),
    #[error("the section {0} is outside the column")]
    Section(SectionPos),
}

pub struct ColumnDraft {
    layout: ColumnLayout,
    column: ColumnPos,
    sections: Vec<DraftSection>,
    outside: Option<OutsideColumn>,
}

impl ColumnDraft {
    #[must_use]
    pub fn new(layout: ColumnLayout) -> Self {
        Self {
            layout,
            column: ColumnPos::new(0, 0),
            sections: Vec::new(),
            outside: None,
        }
    }

    #[must_use]
    pub fn layout(&self) -> ColumnLayout {
        self.layout
    }

    pub fn begin(&mut self, column: ColumnPos, biome: u8) {
        let air = BlockPalette::homogeneous(VoxelId::from(BlockStateId::AIR));
        let biomes = BiomePalette::homogeneous(biome);
        self.column = column;
        self.outside = None;
        self.sections.clear();
        self.sections.extend(
            self.layout
                .section_ys()
                .map(|_| Some((air.clone(), biomes.clone()))),
        );
    }

    pub fn set_block(&mut self, at: BlockPos, state: BlockStateId) {
        let index = self.layout.index_of(SectionPos::from(at).y);
        let section = index
            .filter(|_| ColumnPos::from(at) == self.column)
            .and_then(|index| self.sections.get_mut(index))
            .and_then(Option::as_mut);
        match section {
            Some((blocks, _)) => {
                blocks.set(LocalPos::from(at), VoxelId::from(state));
            }
            None => self.refuse(OutsideColumn::Block(at)),
        }
    }

    pub fn set_section(&mut self, section_y: i32, blocks: BlockPalette, biomes: BiomePalette) {
        let section = (self.layout.index_of(section_y)).and_then(|at| self.sections.get_mut(at));
        match section {
            Some(section) => *section = Some((blocks, biomes)),
            None => self.refuse(OutsideColumn::Section(SectionPos::new(
                self.column.x,
                section_y,
                self.column.z,
            ))),
        }
    }

    pub fn finish(&mut self) -> Result<&mut Vec<DraftSection>, OutsideColumn> {
        match self.outside.take() {
            Some(outside) => Err(outside),
            None => Ok(&mut self.sections),
        }
    }

    fn refuse(&mut self, outside: OutsideColumn) {
        self.outside.get_or_insert(outside);
    }
}
