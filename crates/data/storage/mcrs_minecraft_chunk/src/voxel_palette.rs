use crate::PalettedContainer::Homogeneous;
use crate::section::{Biomes, Blocks};
use crate::{AbstractCube, PalettedContainer, SectionKind};
use mcrs_voxel::{BlockStateId, LocalPos, SectionPos};
use std::hash::Hash;
use std::sync::Arc;

#[derive(Debug, Clone, Default)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
pub struct VoxelPalette<V: Hash + Eq + Copy + Send + Sync + 'static, const DIM: usize>(
    pub PalettedContainer<V, DIM>,
);

impl<V: Hash + Eq + Copy + Send + Sync + 'static, const DIM: usize> VoxelPalette<V, DIM> {
    pub const SIZE: usize = DIM;
    pub const VOLUME: usize = DIM * DIM * DIM;

    pub fn homogeneous(value: V) -> Self {
        Self(PalettedContainer::Homogeneous(value))
    }

    pub fn from_cells(cells: &[V]) -> Option<Self> {
        PalettedContainer::from_cells(cells).map(Self)
    }

    pub fn from_cube(cube: Box<AbstractCube<V, DIM>>) -> Self {
        Self(PalettedContainer::from_cube(cube))
    }

    pub fn fill(&mut self, value: V) {
        self.0 = Homogeneous(value);
    }

    pub fn set_cell(&mut self, x: usize, y: usize, z: usize, value: V) -> Option<V> {
        self.0.set(x, y, z, value)
    }

    pub fn get_cell(&self, x: usize, y: usize, z: usize) -> Option<V> {
        self.0.get(x, y, z)
    }

    #[cfg_attr(
        mcrs_lint,
        expect(
            mcrs::too_many_arguments,
            reason = "the lower and upper bound of the box on each axis, then the value to fill it with"
        )
    )]
    pub fn fill_box(
        &mut self,
        x0: usize,
        x1: usize,
        y0: usize,
        y1: usize,
        z0: usize,
        z1: usize,
        value: V,
    ) {
        self.0.fill_box(x0, x1, y0, y1, z0, z1, value);
    }

    pub fn for_each_distinct<F: FnMut(V)>(&self, mut f: F) {
        self.0.for_each_counted(|value, _| f(value));
    }
}

impl<V: Hash + Eq + Copy + Send + Sync + 'static> VoxelPalette<V, { SectionPos::SIZE }> {
    pub fn get(&self, pos: LocalPos) -> V {
        self.0.get_local(pos)
    }

    pub fn set(&mut self, pos: LocalPos, value: V) -> V {
        self.0.set_local(pos, value)
    }
}

#[derive(Debug)]
pub struct SharedVoxelPalette<const DIM: usize>(pub Arc<VoxelPalette<BlockStateId, DIM>>);

impl<const DIM: usize> Clone for SharedVoxelPalette<DIM> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<const DIM: usize> std::ops::Deref for SharedVoxelPalette<DIM> {
    type Target = VoxelPalette<BlockStateId, DIM>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<const DIM: usize> SharedVoxelPalette<DIM> {
    pub fn new(palette: VoxelPalette<BlockStateId, DIM>) -> Self {
        Self(Arc::new(palette))
    }

    pub fn make_mut(&mut self) -> &mut VoxelPalette<BlockStateId, DIM> {
        Arc::make_mut(&mut self.0)
    }
}

pub type ChunkBlocks = SharedVoxelPalette<{ SectionPos::SIZE }>;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Hash, Debug)]
pub struct VoxelId(pub u16);

impl From<u16> for VoxelId {
    #[inline]
    fn from(id: u16) -> Self {
        VoxelId(id)
    }
}

impl From<mcrs_voxel::BlockStateId> for VoxelId {
    #[inline]
    fn from(id: mcrs_voxel::BlockStateId) -> Self {
        VoxelId(id.number())
    }
}

impl From<VoxelId> for u16 {
    #[inline]
    fn from(id: VoxelId) -> Self {
        id.0
    }
}

impl std::ops::Deref for VoxelId {
    type Target = u16;

    #[inline]
    fn deref(&self) -> &u16 {
        &self.0
    }
}

pub type BlockPalette = VoxelPalette<VoxelId, { SectionPos::SIZE }>;
pub type BiomePalette = VoxelPalette<u8, { SectionPos::SIZE }>;

pub fn section_states(
    blocks: &BlockPalette,
    state_count: usize,
) -> VoxelPalette<BlockStateId, { SectionPos::SIZE }> {
    VoxelPalette(
        blocks
            .0
            .map(|voxel| BlockStateId::checked(voxel.0, state_count).unwrap_or(BlockStateId::AIR)),
    )
}

const _: () = assert!(BlockPalette::SIZE == 1 << Blocks::AXIS_BITS);
const _: () = assert!(BiomePalette::SIZE == 1 << Biomes::AXIS_BITS);
