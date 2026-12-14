use std::collections::BTreeMap;
use std::ops::Range;
use std::sync::Arc;

use mcrs_minecraft_biome::biome_climate::BiomeClimate;
use mcrs_minecraft_biome::source::BiomeSource;
use mcrs_minecraft_block::definition::{BlockDefinitions, Blocks};
use mcrs_minecraft_block_entity::GeneratedBlockEntity;
use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_core::HeightmapName;
use mcrs_minecraft_heightmap::{ColumnHeightmapSet, HeightmapPredicates};
use mcrs_minecraft_registries::Registries;
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_scheduled_tick::{PendingTick, ScheduleTicks};
use mcrs_minecraft_value_provider::HeightContext;
use mcrs_minecraft_volume::{
    Access, BiomeVolume, BlockEntityVolume, BlockEntityVolumeMut, ColumnLayout, Denied,
    HeightVolume, Unavailable, Volume, VoxelStore, VoxelStoreMut,
};
use mcrs_minecraft_worldgen_feature::placer::{
    AccessKind, DeniedAccesses, GenerationKinds, Reach, WorldGenVolume, WorldStates,
    scan_height_at_least, set_held,
};
use mcrs_minecraft_worldgen_feature::template::Template;
use mcrs_minecraft_worldgen_structure::frozen::DimensionStructureTables;
use mcrs_minecraft_worldgen_structure::piece::Start;
use mcrs_minecraft_worldgen_template_place::GeneratedEntity;
use mcrs_voxel::{BlockPos, BlockStateId, BoundingBox, ColumnPos, LocalPos, SectionPos};
use tracing::info_span;

use crate::staging::region_slot;
use crate::stored_biomes::column_cell;
use crate::{
    ColumnBlocks, ColumnDelta, FilledSnapshot, RegionSnapshots, RingCubes, cell_index, rank,
    region_column,
};

pub trait Decoration: Clone + Send + Sync + 'static {
    type Tables: Send + Sync;
    type Scratch: Default + Send + Sync;
    type Error: core::error::Error;

    fn tables(
        registries: &Registries,
        blocks: &Blocks,
        templates: BTreeMap<ResourceLocationBuf, Template>,
    ) -> Result<Self::Tables, Self::Error>;

    fn plan(
        tables: &Self::Tables,
        registries: &Registries,
        blocks: &Blocks,
        seed: u64,
        dimension: &ResourceLocationBuf,
        source: &BiomeSource,
    ) -> Result<Self, Self::Error>;

    fn rung_count(&self) -> usize {
        0
    }

    fn structure_steps(&self, _rung: usize) -> Option<Range<usize>> {
        None
    }

    fn structure_tables(&self) -> Option<&DimensionStructureTables> {
        None
    }

    fn world_states(&self) -> Option<&WorldStates> {
        None
    }

    fn climate(&self) -> Option<&[BiomeClimate]> {
        None
    }

    fn would_survive(
        &self,
        _state: VoxelId,
        _at: BlockPos,
        _get: impl FnMut(BlockPos) -> VoxelId,
    ) -> bool {
        true
    }

    fn run(
        &self,
        _region: &mut ColumnRegion<'_, Self>,
        _rung: usize,
        _starts: &[(ColumnPos, Start)],
        _scratch: &mut Self::Scratch,
    ) {
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct NoDecoration;

impl Decoration for NoDecoration {
    type Tables = ();
    type Scratch = ();
    type Error = core::convert::Infallible;

    fn tables(
        _registries: &Registries,
        _blocks: &Blocks,
        _templates: BTreeMap<ResourceLocationBuf, Template>,
    ) -> Result<(), core::convert::Infallible> {
        Ok(())
    }

    fn plan(
        _tables: &(),
        _registries: &Registries,
        _blocks: &Blocks,
        _seed: u64,
        _dimension: &ResourceLocationBuf,
        _source: &BiomeSource,
    ) -> Result<Self, core::convert::Infallible> {
        Ok(NoDecoration)
    }
}

#[derive(Clone)]
pub struct RegionInputs {
    pub blocks: Arc<BlockDefinitions>,
    pub y_sections: Arc<[i32]>,
    pub predicates: HeightmapPredicates,
    pub height: HeightContext,
}

pub struct RegionScratch<S> {
    column: ColumnBlocks,
    cubes: RingCubes,
    decoration: S,
}

impl<S: Default> Default for RegionScratch<S> {
    fn default() -> Self {
        RegionScratch {
            column: ColumnBlocks::new(&[]),
            cubes: RingCubes::default(),
            decoration: S::default(),
        }
    }
}

pub struct ColumnRegion<'a, D: Decoration> {
    center: ColumnPos,
    layout: ColumnLayout,
    snapshots: &'a RegionSnapshots,
    blocks: &'a mut ColumnBlocks,
    inputs: &'a RegionInputs,
    world: &'a WorldStates,
    decoration: &'a D,
    state_count: usize,
    maps: Option<ColumnHeightmapSet>,
    own: Vec<(u32, VoxelId)>,
    cubes: &'a mut RingCubes,
    block_entities: Vec<GeneratedBlockEntity>,
    entities: Vec<GeneratedEntity>,
    ticks: Vec<PendingTick<GenerationKinds>>,
    denied_accesses: DeniedAccesses,
}

impl<'a, D: Decoration> ColumnRegion<'a, D> {
    pub fn new(
        snapshots: &'a RegionSnapshots,
        blocks: &'a mut ColumnBlocks,
        inputs: &'a RegionInputs,
        world: &'a WorldStates,
        decoration: &'a D,
        cubes: &'a mut RingCubes,
    ) -> Self {
        let y_sections = &snapshots[4].y_sections;
        let layout = ColumnLayout {
            min_section_y: y_sections.first().copied().unwrap_or(0),
            sections: y_sections.len() as u32,
        };
        cubes.begin(y_sections.len());
        Self {
            center: snapshots[4].col,
            layout,
            snapshots,
            blocks,
            inputs,
            world,
            decoration,
            state_count: inputs.blocks.state_count(),
            maps: snapshots[4].maps.clone(),
            own: Vec::new(),
            cubes,
            block_entities: Vec::new(),
            entities: Vec::new(),
            ticks: Vec::new(),
            denied_accesses: DeniedAccesses::default(),
        }
    }

    pub fn center(&self) -> ColumnPos {
        self.center
    }

    pub fn snapshots(&self) -> &RegionSnapshots {
        self.snapshots
    }

    pub fn inputs(&self) -> &RegionInputs {
        self.inputs
    }

    pub fn spawn_entities(&mut self, entities: impl IntoIterator<Item = GeneratedEntity>) {
        self.entities.extend(entities);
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

    fn stored_biome(&self, p: BlockPos) -> Result<u16, Unavailable> {
        let slot = region_slot(self.center, ColumnPos::new(p.x >> 4, p.z >> 4))
            .ok_or(Unavailable::Outside)?;
        let snapshot = self.snapshots.get(slot).ok_or(Unavailable::Outside)?;
        let &first = snapshot.y_sections.first().ok_or(Unavailable::Unloaded)?;
        let (section, y) = column_cell(first, snapshot.y_sections.len(), p.y);
        let (_, biomes) = snapshot
            .sections
            .get(section)
            .and_then(Option::as_ref)
            .ok_or(Unavailable::Unloaded)?;
        let biome = biomes
            .0
            .get((p.x & 15) as usize, y, (p.z & 15) as usize)
            .ok_or(Unavailable::Outside)?;
        Ok(u16::from(biome))
    }

    pub fn finish(self) -> Vec<(ColumnPos, ColumnDelta)> {
        let source_rank = rank(self.center);
        let cubes = self.cubes;
        let mut writes: [Vec<(u32, VoxelId)>; 9] =
            std::array::from_fn(|slot| cubes.drain_writes(slot));
        writes[4] = self.own;
        let mut block_entities: [Vec<GeneratedBlockEntity>; 9] = Default::default();
        for entity in self.block_entities {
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
        for entity in self.entities {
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
        for tick in self.ticks {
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

impl<D: Decoration> Volume for ColumnRegion<'_, D> {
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
        let Some(slot) = region_slot(self.center, column) else {
            return Access::Outside;
        };
        if !self.layout.contains_section_y(section.y) {
            return Access::Outside;
        }
        let Some(snapshot) = self.snapshots.get(slot) else {
            return Access::Outside;
        };
        match snapshot.slot(section.y * 16) {
            Some(_) => Access::Write,
            None => Access::Unloaded,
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

impl<D: Decoration> ColumnRegion<'_, D> {
    fn state(&self, voxel: VoxelId) -> BlockStateId {
        BlockStateId::checked(voxel.0, self.state_count).unwrap_or(BlockStateId::AIR)
    }
}

impl<D: Decoration> VoxelStore for ColumnRegion<'_, D> {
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
        let state = match self.cubes.get(slot, section, local.index()) {
            Some(written) => written,
            None => filled_voxel(snapshot, section, local),
        };
        self.state(state)
    }
}

impl<D: Decoration> VoxelStoreMut for ColumnRegion<'_, D> {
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
        self.own.push((cell, state));
        if let Some(maps) = self.maps.as_mut() {
            let predicates = &self.inputs.predicates;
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

impl<D: Decoration> HeightVolume for ColumnRegion<'_, D> {
    fn heightmap(&self, kind: HeightmapName, x: i32, z: i32) -> Result<i32, Unavailable> {
        if !self.contains(BlockPos::new(x, self.layout.min_y(), z)) {
            return Err(Unavailable::Outside);
        }
        self.map_height(kind, x, z).ok_or(Unavailable::Unloaded)
    }
}

impl<D: Decoration> BiomeVolume for ColumnRegion<'_, D> {
    fn biome_at(&self, p: BlockPos) -> Result<u16, Unavailable> {
        self.stored_biome(p)
    }
}

impl<D: Decoration> BlockEntityVolume for ColumnRegion<'_, D> {
    type BlockEntity = GeneratedBlockEntity;

    fn block_entity(&self, at: BlockPos) -> Result<Option<&GeneratedBlockEntity>, Unavailable> {
        self.access(SectionPos::from(at)).check_read()?;
        if let Some(own) = self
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

impl<D: Decoration> BlockEntityVolumeMut for ColumnRegion<'_, D> {
    fn set_block_entity(
        &mut self,
        at: BlockPos,
        entity: GeneratedBlockEntity,
    ) -> Result<Option<GeneratedBlockEntity>, Denied> {
        self.access(SectionPos::from(at)).check_write()?;
        Ok(set_held(&mut self.block_entities, at, entity))
    }

    fn block_entity_mut(
        &mut self,
        at: BlockPos,
    ) -> Result<Option<&mut GeneratedBlockEntity>, Denied> {
        self.access(SectionPos::from(at)).check_write()?;
        Ok(self
            .block_entities
            .iter_mut()
            .find(|held| held.position() == at))
    }
}

impl<D: Decoration> ScheduleTicks<GenerationKinds> for ColumnRegion<'_, D> {
    fn schedule_tick(&mut self, tick: PendingTick<GenerationKinds>) -> Result<(), Denied> {
        let at = tick.pos();
        self.access(SectionPos::from(at)).check_write()?;
        self.ticks.push(tick);
        Ok(())
    }
}

impl<D: Decoration> WorldGenVolume for ColumnRegion<'_, D> {
    fn world(&self) -> &WorldStates {
        self.world
    }

    fn denied_accesses(&mut self) -> &mut DeniedAccesses {
        &mut self.denied_accesses
    }

    fn get(&mut self, p: BlockPos) -> VoxelId {
        match self.reach(p) {
            Reach::Area => VoxelId(self.voxel(p).number()),
            Reach::OutsideExtent => self.world.void_air,
            Reach::OutsideArea => {
                self.denied_accesses
                    .record(p, AccessKind::Read, Denied::Outside);
                self.world.air
            }
        }
    }

    fn any_height_at_least(
        &mut self,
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
                    let at = BlockPos::new(x_from, min_y, z_from);
                    self.denied_accesses
                        .record(at, AccessKind::Read, Denied::Outside);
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

    fn set(&mut self, p: BlockPos, state: VoxelId) {
        if self.reach(p) == Reach::OutsideExtent {
            return;
        }
        let Some(state) = BlockStateId::checked(state.0, self.state_count) else {
            return;
        };
        match self.access(SectionPos::from(p)).check_write() {
            Ok(()) => {
                self.set_voxel(p, state);
            }
            Err(why) => self.denied_accesses.record(p, AccessKind::Write, why),
        }
    }

    fn extent(&self) -> HeightContext {
        self.inputs.height
    }

    fn would_survive(&mut self, state: VoxelId, p: BlockPos) -> bool {
        let decoration = self.decoration;
        decoration.would_survive(state, p, |q| self.get(q))
    }
}

pub fn run_region<D: Decoration>(
    inputs: &RegionInputs,
    decoration: &D,
    snapshots: &RegionSnapshots,
    rung: usize,
    starts: &[(ColumnPos, Start)],
    scratch: &mut RegionScratch<D::Scratch>,
) -> Vec<(ColumnPos, ColumnDelta)> {
    let Some(world) = decoration.world_states() else {
        return Vec::new();
    };
    let centre = &snapshots[4];
    let _span = info_span!("world::column_run").entered();
    let RegionScratch {
        column,
        cubes,
        decoration: host,
    } = scratch;
    column.reset(&centre.y_sections);
    column.unpack(&centre.sections);
    let mut region = ColumnRegion::new(snapshots, column, inputs, world, decoration, cubes);
    decoration.run(&mut region, rung, starts, host);
    region.finish()
}
