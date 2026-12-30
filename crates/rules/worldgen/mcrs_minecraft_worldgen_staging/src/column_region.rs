use std::convert::Infallible;
use std::ops::Range;

use mcrs_minecraft_block::definition::BlockDefinitions;
use mcrs_minecraft_block_entity::SavedBlockEntity;
use mcrs_minecraft_block_support::BlockSupport;
use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_core::HeightmapName;
use mcrs_minecraft_heightmap::{ColumnHeightmapSet, HeightmapPredicates};
use mcrs_minecraft_scheduled_tick::{PendingTick, ScheduleTicks};
use mcrs_minecraft_value_provider::HeightContext;
use mcrs_minecraft_volume::{
    Access, BlockEntityVolume, BlockEntityVolumeMut, ColumnLayout, Denied, HeightVolume,
    Unavailable, Volume, VoxelStore, VoxelStoreMut,
};
use mcrs_minecraft_worldgen_density_router::NoiseRouter;
use mcrs_minecraft_worldgen_feature::placer::{
    FeatureBuffers, GenerationKinds, WorldGenVolume, scan_height_at_least, set_held,
};
use mcrs_minecraft_worldgen_seed_map::{BiomeBuffers, ColumnBiomes};
use mcrs_minecraft_worldgen_template_place::GeneratedEntity;
use mcrs_voxel::{BlockPos, BlockStateId, BoundingBox, ColumnPos, LocalPos, SectionPos};
use tracing::info_span;

use crate::ring_cubes::RingCubes;
use crate::staging::region_slot;
use crate::stored_biomes::column_cell;
use crate::{
    ColumnBlocks, ColumnDelta, FilledSnapshot, RegionSnapshots, cell_index, rank, region_column,
};

#[derive(Clone, Copy)]
pub struct RegionInputs<'a> {
    pub blocks: &'a BlockDefinitions,
    pub layout: ColumnLayout,
    pub predicates: &'a HeightmapPredicates,
    pub height: HeightContext,
    pub biomes: &'a ColumnBiomes,
    pub router: &'a NoiseRouter,
    pub zoom_seed: i64,
}

#[derive(Default)]
struct RegionHeightmaps {
    held: [Option<ColumnHeightmapSet>; 9],
    current: [bool; 9],
}

impl RegionHeightmaps {
    fn get<'m>(&'m self, slot: usize, filled: &'m ColumnHeightmapSet) -> &'m ColumnHeightmapSet {
        match (self.current.get(slot), self.held.get(slot)) {
            (Some(true), Some(Some(written))) => written,
            _ => filled,
        }
    }

    fn get_mut(
        &mut self,
        slot: usize,
        filled: &ColumnHeightmapSet,
    ) -> Option<&mut ColumnHeightmapSet> {
        let current = self.current.get_mut(slot)?;
        let held = self.held.get_mut(slot)?;
        if !std::mem::replace(current, true)
            && let Some(maps) = held
        {
            maps.surface.0.clone_from(&filled.surface.0);
            maps.solid.0.clone_from(&filled.solid.0);
            maps.motion.0.clone_from(&filled.motion.0);
            maps.no_leaves.0.clone_from(&filled.no_leaves.0);
        }
        Some(held.get_or_insert_with(|| filled.clone()))
    }
}

#[derive(Default)]
pub struct RegionWrites {
    maps: RegionHeightmaps,
    cubes: RingCubes,
    own: Vec<(u32, VoxelId)>,
    block_entities: Vec<SavedBlockEntity>,
    entities: Vec<GeneratedEntity>,
    ticks: Vec<PendingTick<GenerationKinds>>,
}

#[derive(Default)]
pub struct PlaceBuffers {
    writes: RegionWrites,
    feature: FeatureBuffers,
    biome: BiomeBuffers,
}

pub struct ColumnRegion<'a> {
    center: ColumnPos,
    layout: ColumnLayout,
    snapshots: &'a RegionSnapshots,
    blocks: &'a mut ColumnBlocks,
    inputs: &'a RegionInputs<'a>,
    support: &'a BlockSupport,
    state_count: usize,
    writes: &'a mut RegionWrites,
    biome: &'a mut BiomeBuffers,
}

impl<'a> ColumnRegion<'a> {
    pub fn new(
        snapshots: &'a RegionSnapshots,
        blocks: &'a mut ColumnBlocks,
        inputs: &'a RegionInputs<'a>,
        support: &'a BlockSupport,
        writes: &'a mut RegionWrites,
        biome: &'a mut BiomeBuffers,
    ) -> Self {
        let layout = snapshots[4].layout;
        writes.cubes.begin(layout.sections().get() as usize);
        writes.own.clear();
        writes.block_entities.clear();
        writes.entities.clear();
        writes.ticks.clear();
        writes.maps.current = [false; 9];
        Self {
            center: snapshots[4].col,
            layout,
            snapshots,
            blocks,
            inputs,
            support,
            state_count: inputs.blocks.state_count(),
            writes,
            biome,
        }
    }

    pub fn center(&self) -> ColumnPos {
        self.center
    }

    pub fn snapshots(&self) -> &RegionSnapshots {
        self.snapshots
    }

    pub fn inputs(&self) -> &RegionInputs<'a> {
        self.inputs
    }

    pub fn spawn_entities(&mut self, entities: impl IntoIterator<Item = GeneratedEntity>) {
        self.writes.entities.extend(entities);
    }

    #[inline]
    fn locate(&self, p: BlockPos) -> Option<(usize, usize, usize)> {
        let lx = p.x.wrapping_sub(self.center.x.wrapping_mul(16)) as u32;
        let lz = p.z.wrapping_sub(self.center.z.wrapping_mul(16)) as u32;
        if lx < 16 && lz < 16 {
            return Some((4, lx as usize, lz as usize));
        }
        let slot = region_slot(self.center, ColumnPos::new(p.x >> 4, p.z >> 4))?;
        Some((slot, (p.x & 15) as usize, (p.z & 15) as usize))
    }

    fn map_height(&self, kind: HeightmapName, x: i32, z: i32) -> Option<i32> {
        let (slot, lx, lz) = self.locate(BlockPos::new(x, 0, z))?;
        let snapshot = self.snapshots.get(slot)?;
        let maps = self.writes.maps.get(slot, &snapshot.maps);
        let heights = match kind {
            HeightmapName::WorldSurfaceWg => &snapshot.terrain.surface,
            HeightmapName::OceanFloorWg => &snapshot.terrain.solid,
            HeightmapName::WorldSurface => &maps.surface.0,
            HeightmapName::OceanFloor => &maps.solid.0,
            HeightmapName::MotionBlocking => &maps.motion.0,
            HeightmapName::MotionBlockingNoLeaves => &maps.no_leaves.0,
        };
        Some(heights.get(lx, lz))
    }

    fn stored_biome(&self, p: BlockPos) -> Option<u8> {
        let slot = region_slot(self.center, ColumnPos::new(p.x >> 4, p.z >> 4))?;
        let snapshot = self.snapshots.get(slot)?;
        let layout = snapshot.layout;
        let (section, y) = column_cell(
            layout.min_section_y(),
            layout.sections().get() as usize,
            p.y,
        );
        let (_, biomes) = snapshot.sections.get(section)?.as_ref()?;
        biomes.0.get((p.x & 15) as usize, y, (p.z & 15) as usize)
    }

    pub fn finish(self) -> Vec<(ColumnPos, ColumnDelta)> {
        let source_rank = rank(self.center);
        let RegionWrites {
            cubes,
            own,
            block_entities: held_block_entities,
            entities: held_entities,
            ticks: held_ticks,
            ..
        } = self.writes;
        let mut writes: [Vec<(u32, VoxelId)>; 9] =
            std::array::from_fn(|slot| cubes.drain_writes(slot));
        writes[4] = own.clone();
        let mut block_entities: [Vec<SavedBlockEntity>; 9] = Default::default();
        for entity in held_block_entities.drain(..) {
            let at = entity.position();
            let slot = at.and_then(|at| region_slot(self.center, ColumnPos::from(at)));
            match slot.and_then(|slot| block_entities.get_mut(slot)) {
                Some(held) => held.push(entity),
                None => debug_assert!(
                    false,
                    "a block entity at {at:?} left the region of {:?}",
                    self.center
                ),
            }
        }
        let mut entities: [Vec<GeneratedEntity>; 9] = Default::default();
        for entity in held_entities.drain(..) {
            match region_slot(self.center, entity.column()).and_then(|slot| entities.get_mut(slot))
            {
                Some(held) => held.push(entity),
                None => debug_assert!(
                    false,
                    "an entity at {:?} left the region of {:?}",
                    entity.pos, self.center
                ),
            }
        }
        let mut ticks: [Vec<PendingTick<GenerationKinds>>; 9] = Default::default();
        for tick in held_ticks.drain(..) {
            let at = tick.pos();
            let col = ColumnPos::new(at.x >> 4, at.z >> 4);
            if let Some(held) = region_slot(self.center, col).and_then(|slot| ticks.get_mut(slot)) {
                held.push(tick);
            }
        }
        writes
            .into_iter()
            .zip(block_entities)
            .zip(entities)
            .zip(ticks)
            .enumerate()
            .filter(|(_, (((writes, block_entities), entities), ticks))| {
                !writes.is_empty()
                    || !block_entities.is_empty()
                    || !entities.is_empty()
                    || !ticks.is_empty()
            })
            .map(|(slot, (((writes, block_entities), entities), ticks))| {
                let delta = ColumnDelta {
                    source_rank,
                    writes,
                    block_entities,
                    entities,
                    ticks,
                };
                (region_column(self.center, slot), delta)
            })
            .collect()
    }
}

impl Volume for ColumnRegion<'_> {
    fn bounds(&self) -> BoundingBox {
        BoundingBox {
            min: BlockPos::new(
                (self.center.x - 1) * 16,
                self.layout.min_y(),
                (self.center.z - 1) * 16,
            ),
            max: BlockPos::new(
                (self.center.x + 2) * 16 - 1,
                self.layout.min_y() + self.layout.height().get() as i32 - 1,
                (self.center.z + 2) * 16 - 1,
            ),
        }
    }

    fn access(&self, section: SectionPos) -> Access {
        let column = ColumnPos::new(section.x, section.z);
        if region_slot(self.center, column).is_some() && self.layout.contains_section_y(section.y) {
            Access::Write
        } else {
            Access::Outside
        }
    }

    fn column_layout(&self) -> Option<ColumnLayout> {
        Some(self.layout)
    }
}

fn filled_voxel(snapshot: &FilledSnapshot, section: usize, local: LocalPos) -> VoxelId {
    snapshot
        .sections
        .get(section)
        .and_then(Option::as_ref)
        .map_or(VoxelId::default(), |(blocks, _)| blocks.0.get_local(local))
}

impl ColumnRegion<'_> {
    fn state(&self, voxel: VoxelId) -> BlockStateId {
        BlockStateId::checked(voxel.0, self.state_count).unwrap_or(BlockStateId::AIR)
    }
}

impl VoxelStore for ColumnRegion<'_> {
    fn voxel(&self, p: BlockPos) -> BlockStateId {
        let Some((slot, lx, lz)) = self.locate(p) else {
            debug_assert!(false, "a read at {p} left the region of {:?}", self.center);
            return BlockStateId::AIR;
        };
        if slot == 4 {
            let state = self.blocks.get(lx as i32, p.y, lz as i32);
            return self.state(state.unwrap_or_default());
        }
        let Some(snapshot) = self.snapshots.get(slot) else {
            return BlockStateId::AIR;
        };
        let Some(section) = snapshot.slot(p.y) else {
            return BlockStateId::AIR;
        };
        let local = LocalPos::from(p);
        let state = match self.writes.cubes.get(slot, section, local.index()) {
            Some(written) => written,
            None => filled_voxel(snapshot, section, local),
        };
        self.state(state)
    }
}

impl VoxelStoreMut for ColumnRegion<'_> {
    fn set_voxel(&mut self, p: BlockPos, state: BlockStateId) -> BlockStateId {
        let state = VoxelId(state.number());
        let Some((slot, lx, lz)) = self.locate(p) else {
            debug_assert!(false, "a write at {p} left the region of {:?}", self.center);
            return BlockStateId::AIR;
        };
        let Some(snapshot) = self.snapshots.get(slot) else {
            return BlockStateId::AIR;
        };
        let Some(section) = snapshot.slot(p.y) else {
            return BlockStateId::AIR;
        };
        let local = LocalPos::from(p);
        let predicates = self.inputs.predicates;
        let kinds = predicates.get(state);
        if slot != 4 {
            let old = self
                .writes
                .cubes
                .replace(slot, section, local.index(), state)
                .unwrap_or_else(|| filled_voxel(snapshot, section, local));
            let RegionWrites { cubes, maps, .. } = &mut *self.writes;
            let read = |at: i32| {
                let local = LocalPos::from(BlockPos::new(p.x, at, p.z));
                snapshot.slot(at).map_or(VoxelId::default(), |section| {
                    cubes
                        .get(slot, section, local.index())
                        .unwrap_or_else(|| filled_voxel(snapshot, section, local))
                })
            };
            if let Some(maps) = maps.get_mut(slot, &snapshot.maps) {
                maps.apply_write(lx, lz, p.y, kinds, predicates, &read);
            }
            return self.state(old);
        }
        let old = self
            .blocks
            .get(lx as i32, p.y, lz as i32)
            .unwrap_or_default();
        self.blocks.set(lx as i32, p.y, lz as i32, state);
        self.writes.own.push((cell_index(section, local), state));
        let read = |at: i32| {
            self.blocks
                .get(lx as i32, at, lz as i32)
                .unwrap_or_default()
        };
        if let Some(maps) = self.writes.maps.get_mut(4, &snapshot.maps) {
            maps.apply_write(lx, lz, p.y, kinds, predicates, &read);
        }
        self.state(old)
    }
}

impl HeightVolume for ColumnRegion<'_> {
    fn heightmap(&self, kind: HeightmapName, x: i32, z: i32) -> Result<i32, Unavailable> {
        if !self.contains(BlockPos::new(x, self.layout.min_y(), z)) {
            return Err(Unavailable::Outside);
        }
        self.map_height(kind, x, z).ok_or(Unavailable::Outside)
    }
}

impl BlockEntityVolume for ColumnRegion<'_> {
    type BlockEntity = SavedBlockEntity;

    fn block_entity(&self, at: BlockPos) -> Result<Option<&SavedBlockEntity>, Unavailable> {
        self.access(SectionPos::from(at)).check_read()?;
        if let Some(own) = self
            .writes
            .block_entities
            .iter()
            .find(|held| held.position() == Some(at))
        {
            return Ok(Some(own));
        }
        let column = ColumnPos::new(at.x >> 4, at.z >> 4);
        Ok(region_slot(self.center, column).and_then(|slot| {
            self.snapshots
                .get(slot)?
                .block_entities
                .iter()
                .find(|held| held.position() == Some(at))
        }))
    }
}

impl BlockEntityVolumeMut for ColumnRegion<'_> {
    fn set_block_entity(
        &mut self,
        at: BlockPos,
        entity: SavedBlockEntity,
    ) -> Result<Option<SavedBlockEntity>, Denied> {
        self.access(SectionPos::from(at)).check_write()?;
        Ok(set_held(&mut self.writes.block_entities, at, entity))
    }
}

impl ScheduleTicks<GenerationKinds> for ColumnRegion<'_> {
    fn schedule_tick(&mut self, tick: PendingTick<GenerationKinds>) -> Result<(), Denied> {
        let at = tick.pos();
        self.access(SectionPos::from(at)).check_write()?;
        self.writes.ticks.push(tick);
        Ok(())
    }
}

impl WorldGenVolume for ColumnRegion<'_> {
    fn voxel_in_area(&self, p: BlockPos) -> VoxelId {
        VoxelId(self.voxel(p).number())
    }

    fn reaches_height(
        &self,
        kind: HeightmapName,
        xs: Range<i32>,
        zs: Range<i32>,
        floor: i32,
    ) -> bool {
        if !matches!(kind, HeightmapName::OceanFloorWg) || xs.is_empty() || zs.is_empty() {
            return scan_height_at_least(self, kind, xs, zs, floor);
        }
        let min_y = self.extent().min_y;
        let outside_reaches = min_y >= floor;
        for chunk_z in (zs.start >> 4)..=((zs.end - 1) >> 4) {
            for chunk_x in (xs.start >> 4)..=((xs.end - 1) >> 4) {
                let x_from = xs.start.max(chunk_x * 16);
                let x_to = xs.end.min(chunk_x * 16 + 16);
                let z_from = zs.start.max(chunk_z * 16);
                let z_to = zs.end.min(chunk_z * 16 + 16);
                let Some(slot) = region_slot(self.center, ColumnPos::new(chunk_x, chunk_z)) else {
                    if outside_reaches {
                        return true;
                    }
                    continue;
                };
                let Some(terrain) = self.snapshots.get(slot).map(|snapshot| &snapshot.terrain)
                else {
                    if outside_reaches {
                        return true;
                    }
                    continue;
                };
                if terrain.solid_reaches(x_from..x_to, z_from..z_to, floor) {
                    return true;
                }
            }
        }
        false
    }

    fn write(&mut self, p: BlockPos, state: BlockStateId) -> Result<(), Denied> {
        self.access(SectionPos::from(p)).check_write()?;
        self.set_voxel(p, state);
        Ok(())
    }

    fn biome(&mut self, p: BlockPos) -> u8 {
        if let Some(biome) = self.stored_biome(p) {
            return biome;
        }
        let inputs = self.inputs;
        inputs.biomes.stored_biome_at(
            inputs.router,
            self.biome,
            inputs.zoom_seed,
            inputs.layout.section_ys(),
            p,
        )
    }

    fn extent(&self) -> HeightContext {
        self.inputs.height
    }

    fn survives(
        &self,
        state: VoxelId,
        p: BlockPos,
        mut get: impl FnMut(BlockPos) -> VoxelId,
    ) -> bool {
        let Ok(stays) = self
            .support
            .can_stay::<Infallible>(self.state(state), p, |at| Ok(self.state(get(at))));
        stays
    }
}

pub fn run_region(
    inputs: &RegionInputs<'_>,
    support: &BlockSupport,
    snapshots: &RegionSnapshots,
    column: &mut ColumnBlocks,
    buffers: &mut PlaceBuffers,
    decorate: impl FnOnce(&mut ColumnRegion<'_>, &mut FeatureBuffers),
) -> Vec<(ColumnPos, ColumnDelta)> {
    let centre = &snapshots[4];
    let _span = info_span!("world::column_run").entered();
    let PlaceBuffers {
        writes,
        feature,
        biome,
    } = buffers;
    column.reset(centre.layout);
    column.unpack(&centre.sections);
    let mut region = ColumnRegion::new(snapshots, column, inputs, support, writes, biome);
    decorate(&mut region, feature);
    region.finish()
}
