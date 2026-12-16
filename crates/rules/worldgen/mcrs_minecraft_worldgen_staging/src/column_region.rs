use std::ops::Range;

use mcrs_minecraft_block::definition::BlockDefinitions;
use mcrs_minecraft_block_entity::GeneratedBlockEntity;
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
    FeatureBuffers, GenerationKinds, SurviveRules, WorldGenVolume, WorldStates,
    scan_height_at_least, set_held,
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
    pub y_sections: &'a [i32],
    pub predicates: &'a HeightmapPredicates,
    pub height: HeightContext,
    pub biomes: &'a ColumnBiomes,
    pub router: &'a NoiseRouter,
    pub zoom_seed: i64,
}

#[derive(Default)]
pub struct RegionWrites {
    cubes: RingCubes,
    own: Vec<(u32, VoxelId)>,
    block_entities: Vec<GeneratedBlockEntity>,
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
    survive: &'a SurviveRules,
    states: &'a WorldStates,
    state_count: usize,
    maps: Option<ColumnHeightmapSet>,
    writes: &'a mut RegionWrites,
    biome: &'a mut BiomeBuffers,
}

impl<'a> ColumnRegion<'a> {
    pub fn new(
        snapshots: &'a RegionSnapshots,
        blocks: &'a mut ColumnBlocks,
        inputs: &'a RegionInputs<'a>,
        survive: &'a SurviveRules,
        states: &'a WorldStates,
        writes: &'a mut RegionWrites,
        biome: &'a mut BiomeBuffers,
    ) -> Self {
        let y_sections = &snapshots[4].y_sections;
        let layout = ColumnLayout {
            min_section_y: y_sections.first().copied().unwrap_or(0),
            sections: y_sections.len() as u32,
        };
        writes.cubes.begin(y_sections.len());
        writes.own.clear();
        writes.block_entities.clear();
        writes.entities.clear();
        writes.ticks.clear();
        Self {
            center: snapshots[4].col,
            layout,
            snapshots,
            blocks,
            inputs,
            survive,
            states,
            state_count: inputs.blocks.state_count(),
            maps: snapshots[4].maps.clone(),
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
        let maps = || {
            if slot == 4 {
                self.maps.as_ref()
            } else {
                snapshot.maps.as_ref()
            }
        };
        let heights = match kind {
            HeightmapName::WorldSurfaceWg => &snapshot.terrain.as_ref()?.surface,
            HeightmapName::OceanFloorWg => &snapshot.terrain.as_ref()?.solid,
            HeightmapName::WorldSurface => &maps()?.surface.0,
            HeightmapName::OceanFloor => &maps()?.solid.0,
            HeightmapName::MotionBlocking => &maps()?.motion.0,
            HeightmapName::MotionBlockingNoLeaves => &maps()?.no_leaves.0,
        };
        Some(heights.get(lx, lz))
    }

    fn stored_biome(&self, p: BlockPos) -> Option<u8> {
        let slot = region_slot(self.center, ColumnPos::new(p.x >> 4, p.z >> 4))?;
        let snapshot = self.snapshots.get(slot)?;
        let &first = snapshot.y_sections.first()?;
        let (section, y) = column_cell(first, snapshot.y_sections.len(), p.y);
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
        } = self.writes;
        let mut writes: [Vec<(u32, VoxelId)>; 9] =
            std::array::from_fn(|slot| cubes.drain_writes(slot));
        writes[4] = own.clone();
        let mut block_entities: [Vec<GeneratedBlockEntity>; 9] = Default::default();
        for entity in held_block_entities.drain(..) {
            let at = entity.position();
            let col = ColumnPos::new(at.x >> 4, at.z >> 4);
            match region_slot(self.center, col).and_then(|slot| block_entities.get_mut(slot)) {
                Some(held) => held.push(entity),
                None => debug_assert!(
                    false,
                    "a block entity at {at} left the region of {:?}",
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
                self.layout.min_y() + self.layout.height() as i32 - 1,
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
        let cell = cell_index(section, local);
        if slot != 4 {
            let old = self
                .writes
                .cubes
                .replace(slot, section, local.index(), state)
                .unwrap_or_else(|| filled_voxel(snapshot, section, local));
            return self.state(old);
        }
        let old = self
            .blocks
            .get(lx as i32, p.y, lz as i32)
            .unwrap_or_default();
        self.blocks.set(lx as i32, p.y, lz as i32, state);
        self.writes.own.push((cell, state));
        if let Some(maps) = self.maps.as_mut() {
            let predicates = self.inputs.predicates;
            let kinds = predicates.get(state);
            let read = |at: i32| {
                self.blocks
                    .get(lx as i32, at, lz as i32)
                    .unwrap_or_default()
            };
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
        self.map_height(kind, x, z).ok_or(Unavailable::Unloaded)
    }
}

impl BlockEntityVolume for ColumnRegion<'_> {
    type BlockEntity = GeneratedBlockEntity;

    fn block_entity(&self, at: BlockPos) -> Result<Option<&GeneratedBlockEntity>, Unavailable> {
        self.access(SectionPos::from(at)).check_read()?;
        if let Some(own) = self
            .writes
            .block_entities
            .iter()
            .find(|held| held.position() == at)
        {
            return Ok(Some(own));
        }
        let column = ColumnPos::new(at.x >> 4, at.z >> 4);
        Ok(region_slot(self.center, column).and_then(|slot| {
            self.snapshots
                .get(slot)?
                .block_entities
                .iter()
                .find(|held| held.position() == at)
        }))
    }
}

impl BlockEntityVolumeMut for ColumnRegion<'_> {
    fn set_block_entity(
        &mut self,
        at: BlockPos,
        entity: GeneratedBlockEntity,
    ) -> Result<Option<GeneratedBlockEntity>, Denied> {
        self.access(SectionPos::from(at)).check_write()?;
        Ok(set_held(&mut self.writes.block_entities, at, entity))
    }

    fn block_entity_mut(
        &mut self,
        at: BlockPos,
    ) -> Result<Option<&mut GeneratedBlockEntity>, Denied> {
        self.access(SectionPos::from(at)).check_write()?;
        Ok(self
            .writes
            .block_entities
            .iter_mut()
            .find(|held| held.position() == at))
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
                let Some(terrain) = self
                    .snapshots
                    .get(slot)
                    .and_then(|snapshot| snapshot.terrain.as_ref())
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
        let sections = inputs
            .y_sections
            .first()
            .map_or(0..0, |&first| first..first + inputs.y_sections.len() as i32);
        inputs
            .biomes
            .stored_biome_at(inputs.router, self.biome, inputs.zoom_seed, sections, p)
    }

    fn extent(&self) -> HeightContext {
        self.inputs.height
    }

    fn survives(&self, state: VoxelId, p: BlockPos, get: impl FnMut(BlockPos) -> VoxelId) -> bool {
        self.states
            .block_of(state)
            .and_then(|block| self.survive.get(&block))
            .is_none_or(|rule| rule.test(state, p, get))
    }
}

pub fn run_region(
    inputs: &RegionInputs<'_>,
    survive: &SurviveRules,
    states: &WorldStates,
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
    column.reset(&centre.y_sections);
    column.unpack(&centre.sections);
    let mut region = ColumnRegion::new(snapshots, column, inputs, survive, states, writes, biome);
    decorate(&mut region, feature);
    region.finish()
}
