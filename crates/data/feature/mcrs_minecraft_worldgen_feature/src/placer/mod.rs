use std::ops::Range;
use std::sync::Arc;

use fixedbitset::FixedBitSet;
use mcrs_minecraft_chunk::VoxelId;
use mcrs_voxel::BlockPos;
use mcrs_voxel::BlockStateId;

use mcrs_minecraft_block_key::fluid_keys::Fluid;
use mcrs_minecraft_core::HeightmapName;
use mcrs_minecraft_scheduled_tick::{Kinds, ScheduleTicks};
use mcrs_minecraft_value_provider::HeightContext;
use mcrs_minecraft_volume::{
    BlockEntityVolumeMut, BlockVolumeMut, Denied, HeightVolume, Unavailable,
};

use mcrs_minecraft_block_entity::SavedBlockEntity;

mod decoration;
mod denied_accesses;
mod modifier;
mod predicate;
mod reach;
mod site;
mod states;
mod tree_buffers;

pub use decoration::ColumnDecoration;
pub use denied_accesses::DeniedAccesses;
pub use modifier::Modifier;
use modifier::apply_modifier;
pub use predicate::{Predicate, Rule, mask_of, single_state};
pub use reach::Reach;
pub use site::Site;
pub use states::{BlockLayout, PropertyLayout, StateCount, WorldStates, with_digit};
pub use tree_buffers::{
    Branch, DecoratorBuffers, FoliageAttachment, MAX_LEAF_DISTANCE, SetOrder, TreeBuffers,
    TrunkFootprint,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GenerationKinds;

impl Kinds for GenerationKinds {
    type Block = BlockStateId;
    type Fluid = Fluid;
}

pub trait WorldGenVolume:
    BlockVolumeMut
    + HeightVolume
    + ScheduleTicks<GenerationKinds>
    + BlockEntityVolumeMut<BlockEntity = SavedBlockEntity>
{
    fn reach(&self, p: BlockPos) -> Reach {
        Reach::of(self.bounds(), p)
    }

    fn voxel_in_area(&self, p: BlockPos) -> VoxelId {
        self.block(p)
            .map_or(VoxelId::default(), |state| VoxelId(state.number()))
    }

    fn write(&mut self, p: BlockPos, state: BlockStateId) -> Result<(), Denied> {
        self.set_block(p, state).map(drop)
    }

    fn reaches_height(
        &self,
        kind: HeightmapName,
        xs: Range<i32>,
        zs: Range<i32>,
        floor: i32,
    ) -> bool {
        scan_height_at_least(self, kind, xs, zs, floor)
    }

    fn biome(&mut self, p: BlockPos) -> u8;

    fn extent(&self) -> HeightContext;

    fn survives(&self, state: VoxelId, p: BlockPos, get: impl FnMut(BlockPos) -> VoxelId) -> bool;
}

pub(crate) fn column_height<W: WorldGenVolume + ?Sized>(
    volume: &W,
    kind: HeightmapName,
    x: i32,
    z: i32,
) -> i32 {
    let min_y = volume.extent().min_y;
    if volume.reach(BlockPos::new(x, min_y, z)) == Reach::OutsideArea {
        return min_y;
    }
    match volume.heightmap(kind, x, z) {
        Ok(height) => height,
        Err(Unavailable::Outside | Unavailable::Unloaded | Unavailable::Foreign) => min_y,
    }
}

pub fn scan_height_at_least<W: WorldGenVolume + ?Sized>(
    volume: &W,
    kind: HeightmapName,
    xs: Range<i32>,
    zs: Range<i32>,
    floor: i32,
) -> bool {
    xs.into_iter().any(|x| {
        zs.clone()
            .any(|z| column_height(volume, kind, x, z) >= floor)
    })
}

pub type BiomeMask = Arc<FixedBitSet>;

#[derive(Debug, Default)]
pub struct PlacerBuffers {
    pending: Vec<(BlockPos, usize)>,
    outputs: Vec<BlockPos>,
}

#[derive(Debug, Default)]
pub struct OreBuffers {
    pub spheres: Vec<[f64; 4]>,
    pub column_min_y: Vec<i32>,
    pub column_max_y: Vec<i32>,
}

#[derive(Debug, Default)]
pub struct FeatureBuffers {
    pub placer: PlacerBuffers,
    pub nested: Vec<PlacerBuffers>,
    pub ore: OreBuffers,
    pub slots: Vec<usize>,
    pub present: Vec<FixedBitSet>,
    pub tree: Vec<TreeBuffers>,
}

pub fn place<W: WorldGenVolume>(
    modifiers: &[Modifier],
    site: &mut Site<'_, W>,
    scratch: &mut PlacerBuffers,
    origin: BlockPos,
    carries: &impl Fn(u8) -> bool,
    mut generate: impl FnMut(&mut Site<'_, W>, BlockPos) -> bool,
) -> bool {
    if modifiers.is_empty() {
        return generate(site, origin);
    }

    scratch.pending.clear();
    scratch.pending.push((origin, 0));

    let mut placed_any = false;
    while let Some((pos, index)) = scratch.pending.pop() {
        let Some(modifier) = modifiers.get(index) else {
            continue;
        };
        apply_modifier(modifier, site, pos, carries, &mut scratch.outputs);
        let next = index + 1;
        if next < modifiers.len() {
            scratch
                .pending
                .extend(scratch.outputs.iter().rev().map(|&at| (at, next)));
        } else {
            for &at in &scratch.outputs {
                placed_any |= generate(site, at);
            }
        }
        scratch.outputs.clear();
    }
    placed_any
}

pub struct FeatureRow<'a, N> {
    pub step: usize,
    pub features: &'a [N],
    pub present: &'a FixedBitSet,
}

pub fn decorate<'a, N: 'a, W: WorldGenVolume>(
    rows: impl IntoIterator<Item = FeatureRow<'a, N>>,
    placement: impl Fn(&N) -> &[Modifier],
    carries: impl Fn(u8, usize, usize) -> bool,
    column: &mut ColumnDecoration<'_, W>,
    scratch: &mut PlacerBuffers,
    mut generate: impl FnMut((usize, usize), &N, &mut Site<'_, W>, BlockPos) -> bool,
    mut report: impl FnMut((usize, usize), &N, BlockPos),
) {
    let origin = column.origin;
    for FeatureRow {
        step,
        features,
        present,
    } in rows
    {
        for (index, node) in features
            .iter()
            .enumerate()
            .filter(|(index, _)| present.contains(*index))
        {
            let mut rng = column.feature_rng(step, index);
            let mut denied = DeniedAccesses::default();
            let mut site = column.site(&mut denied, &mut rng);
            let carry = |biome: u8| carries(biome, step, index);
            place(
                placement(node),
                &mut site,
                scratch,
                origin,
                &carry,
                |site, at| generate((step, index), node, site, at),
            );
            if let Some(first) = denied.first() {
                report((step, index), node, first);
            }
        }
    }
}

pub fn set_held(
    held: &mut Vec<SavedBlockEntity>,
    at: BlockPos,
    entity: SavedBlockEntity,
) -> Option<SavedBlockEntity> {
    if let Some(slot) = held.iter_mut().find(|held| held.position() == Some(at)) {
        Some(std::mem::replace(slot, entity))
    } else {
        held.push(entity);
        None
    }
}
