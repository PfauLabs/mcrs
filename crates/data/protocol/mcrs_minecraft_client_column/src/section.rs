use mcrs_minecraft_chunk::section::Biomes;
use mcrs_minecraft_chunk::{PalettedContainer, SectionKind};
use mcrs_voxel::{BlockStateId, LocalPos};

pub const AIR: BlockStateId = BlockStateId::AIR;

#[derive(Clone)]
pub struct Section {
    pub biomes: PalettedContainer<u8, { Biomes::SIZE }>,
    pub blocks: Option<StoredBlocks>,
}

#[derive(Clone)]
pub struct StoredBlocks {
    pub cells: Box<[BlockStateId; LocalPos::COUNT]>,
    pub states: Vec<BlockStateId>,
}

impl Section {
    pub fn uniform_biome(&self) -> Option<u8> {
        match &self.biomes {
            PalettedContainer::Homogeneous(biome) => Some(*biome),
            PalettedContainer::Heterogeneous(_) => None,
        }
    }
}

impl StoredBlocks {
    pub fn filled(state: BlockStateId) -> Self {
        Self {
            cells: Box::new([state; LocalPos::COUNT]),
            states: vec![state],
        }
    }
}
