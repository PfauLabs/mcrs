use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_worldgen_feature::placer::StateMask;
use rustc_hash::FxHashMap as HashMap;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WallSide {
    #[default]
    None,
    Low,
    Tall,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CarpetShape {
    pub base: bool,
    pub sides: [WallSide; 4],
}

impl CarpetShape {
    pub fn index(self) -> usize {
        self.sides
            .iter()
            .fold(usize::from(self.base), |acc, side| acc * 3 + *side as usize)
    }

    pub(crate) fn has_faces(self) -> bool {
        self.base || self.sides.iter().any(|side| *side != WallSide::None)
    }
}

pub const SHAPE_COUNT: usize = 2 * 3 * 3 * 3 * 3;

#[derive(Clone, Debug)]
pub struct MossyCarpetStates {
    pub by_shape: [VoxelId; SHAPE_COUNT],
    pub by_state: HashMap<u16, CarpetShape>,
    pub attaches: [StateMask; 4],
    pub air: VoxelId,
    pub world_seed: i64,
}

impl MossyCarpetStates {
    pub fn holds(&self, state: VoxelId) -> bool {
        self.by_state.contains_key(&state.0)
    }

    pub(crate) fn state(&self, shape: CarpetShape) -> VoxelId {
        self.by_shape
            .get(shape.index())
            .copied()
            .unwrap_or(self.air)
    }

    pub(crate) fn shape(&self, state: VoxelId) -> Option<CarpetShape> {
        self.by_state.get(&state.0).copied()
    }
}
