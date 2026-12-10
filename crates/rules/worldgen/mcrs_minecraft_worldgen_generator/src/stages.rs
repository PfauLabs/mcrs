use mcrs_voxel::{BlockPos, BlockStateId, BoundingBox, ColumnPos, LocalPos, SectionPos};
use std::ops::Range;
use std::sync::Arc;

use fixedbitset::FixedBitSet;
use mcrs_minecraft_block_entity::GeneratedBlockEntity;
use mcrs_minecraft_block_predicate::predicate::HeightmapName;
use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_scheduled_tick::{PendingTick, ScheduleTicks};
use mcrs_minecraft_value_provider::HeightContext;
use mcrs_minecraft_volume::{
    Access, BiomeVolume, BlockEntityVolume, BlockEntityVolumeMut, ColumnLayout, Denied,
    HeightVolume, Unavailable, Volume, VoxelStore, VoxelStoreMut,
};
use mcrs_minecraft_worldgen_feature::placer::{
    GenerationKinds, StateMask, WorldGenVolume, WorldStates, decorate, scan_height_at_least,
    set_held,
};
use mcrs_minecraft_worldgen_structure::piece::Start;
use mcrs_minecraft_worldgen_template_place::GeneratedEntity;
use tracing::info_span;

use crate::feature_program::FeatureProgram;
use crate::generator::decoration_seed;
use crate::structures::place::{column_clip, place_structures};
use crate::{DecorationScratch, GenerationScratch};
use mcrs_minecraft_heightmap::{
    ColumnHeightmapSet, HeightmapPredicates, build_column_heightmaps, rebuild_column_heightmaps,
};
use mcrs_minecraft_worldgen_seed_map::StructureIndex;
use mcrs_minecraft_worldgen_staging::ColumnBlocks;
use mcrs_minecraft_worldgen_staging::RingCubes;
use mcrs_minecraft_worldgen_staging::{
    ColumnDelta, FilledSnapshot, RegionSnapshots, cell_index, column_cell, rank, region_column,
    region_slot,
};
use mcrs_minecraft_worldgen_terrain::TerrainContext;

#[derive(Clone)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::resource::Resource))]
pub struct FillContext {
    pub terrain: TerrainContext,
    pub structures: Option<Arc<StructureIndex>>,
    pub world: Option<Arc<WorldStates>>,
    pub features: Option<Arc<FeatureProgram>>,
}

impl FillContext {
    #[must_use]
    pub fn structure_steps(&self, rung: usize) -> Option<Range<usize>> {
        let steps = self.features()?.rung_steps(rung)?;
        self.structures
            .as_deref()?
            .places_in(&steps)
            .then_some(steps)
    }

    pub fn features(&self) -> Option<&FeatureProgram> {
        self.features.as_deref()
    }

    pub fn rungs(&self) -> usize {
        self.features().map_or(0, FeatureProgram::rung_count)
    }
}

pub struct ColumnRegion<'a> {
    center: ColumnPos,
    layout: ColumnLayout,
    snapshots: &'a RegionSnapshots,
    blocks: &'a mut ColumnBlocks,
    ctx: &'a FillContext,
    program: &'a FeatureProgram,
    world: &'a WorldStates,
    state_count: usize,
    maps: Option<ColumnHeightmapSet>,
    own: Vec<(u32, VoxelId)>,
    cubes: &'a mut RingCubes,
    block_entities: Vec<GeneratedBlockEntity>,
    entities: Vec<GeneratedEntity>,
    ticks: Vec<PendingTick<GenerationKinds>>,
}

impl<'a> ColumnRegion<'a> {
    pub fn new(
        snapshots: &'a RegionSnapshots,
        blocks: &'a mut ColumnBlocks,
        ctx: &'a FillContext,
        program: &'a FeatureProgram,
        world: &'a WorldStates,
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
            ctx,
            program,
            world,
            state_count: ctx.terrain.blocks.state_count(),
            maps: snapshots[4].maps.clone(),
            own: Vec::new(),
            cubes,
            block_entities: Vec::new(),
            entities: Vec::new(),
            ticks: Vec::new(),
        }
    }

    pub fn center(&self) -> ColumnPos {
        self.center
    }

    pub fn set_entities(&mut self, entities: Vec<GeneratedEntity>) {
        self.entities = entities;
    }

    #[inline]
    fn locate(&self, p: BlockPos) -> Option<(usize, usize, usize)> {
        let lx = p.x.wrapping_sub(self.center.x.wrapping_mul(16)) as u32;
        let lz = p.z.wrapping_sub(self.center.z.wrapping_mul(16)) as u32;
        if lx < 16 && lz < 16 {
            return Some((4, lx as usize, lz as usize));
        }
        let slot = region_slot(
            self.center,
            ColumnPos::new(p.x.div_euclid(16), p.z.div_euclid(16)),
        )?;
        Some((
            slot,
            p.x.rem_euclid(16) as usize,
            p.z.rem_euclid(16) as usize,
        ))
    }

    pub fn map_height(&self, kind: HeightmapName, x: i32, z: i32) -> Option<i32> {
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
        let slot = region_slot(
            self.center,
            ColumnPos::new(p.x.div_euclid(16), p.z.div_euclid(16)),
        )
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
            .get(p.x.rem_euclid(16) as usize, y, p.z.rem_euclid(16) as usize)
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
            let col = ColumnPos::new(at.x.div_euclid(16), at.z.div_euclid(16));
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
            let col = ColumnPos::new(at.x.div_euclid(16), at.z.div_euclid(16));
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
        let state = match self.cubes.get(slot, section, local.index()) {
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
            let predicates = &self.ctx.terrain.predicates;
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

impl BiomeVolume for ColumnRegion<'_> {
    fn biome_at(&self, p: BlockPos) -> Result<u16, Unavailable> {
        self.stored_biome(p)
    }
}

impl BlockEntityVolume for ColumnRegion<'_> {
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
        let column = ColumnPos::new(at.x.div_euclid(16), at.z.div_euclid(16));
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

impl ScheduleTicks<GenerationKinds> for ColumnRegion<'_> {
    fn schedule_tick(&mut self, tick: PendingTick<GenerationKinds>) -> Result<(), Denied> {
        let at = tick.pos();
        self.access(SectionPos::from(at)).check_write()?;
        self.ticks.push(tick);
        Ok(())
    }
}

impl WorldGenVolume for ColumnRegion<'_> {
    fn world(&self) -> &WorldStates {
        self.world
    }

    fn get(&self, p: BlockPos) -> VoxelId {
        VoxelId(self.voxel(p).number())
    }

    fn any_height_at_least(
        &self,
        kind: HeightmapName,
        xs: Range<i32>,
        zs: Range<i32>,
        floor: i32,
    ) -> bool {
        if !matches!(kind, HeightmapName::OceanFloorWg) || xs.is_empty() || zs.is_empty() {
            return scan_height_at_least(self, kind, xs, zs, floor);
        }
        let outside_reaches = self.extent().min_y >= floor;
        for chunk_z in zs.start.div_euclid(16)..=(zs.end - 1).div_euclid(16) {
            for chunk_x in xs.start.div_euclid(16)..=(xs.end - 1).div_euclid(16) {
                let terrain = region_slot(self.center, ColumnPos::new(chunk_x, chunk_z))
                    .and_then(|slot| self.snapshots.get(slot)?.terrain.as_ref());
                let Some(terrain) = terrain else {
                    if outside_reaches {
                        return true;
                    }
                    continue;
                };
                let x_from = xs.start.max(chunk_x * 16);
                let x_to = xs.end.min(chunk_x * 16 + 16);
                let z_from = zs.start.max(chunk_z * 16);
                let z_to = zs.end.min(chunk_z * 16 + 16);
                if terrain.solid_reaches(x_from..x_to, z_from..z_to, floor) {
                    return true;
                }
            }
        }
        false
    }

    fn set(&mut self, p: BlockPos, state: VoxelId) {
        if let Some(state) = BlockStateId::checked(state.0, self.state_count) {
            self.set_voxel(p, state);
        }
    }

    fn extent(&self) -> HeightContext {
        self.ctx.terrain.height_context()
    }

    fn would_survive(&self, state: VoxelId, p: BlockPos) -> bool {
        self.program
            .would_survive(self.world, state, p, |q| self.get(q))
    }
}

impl ColumnRegion<'_> {
    pub fn run(
        &mut self,
        rung: usize,
        starts: &[(ColumnPos, Start)],
        decoration: &mut DecorationScratch,
    ) {
        let ctx = self.ctx;
        let program = self.program;
        let region = self;
        let col = region.center();
        let Some(steps) = program.rung_steps(rung) else {
            return;
        };

        let mut slots: Vec<usize> = Vec::new();
        for snapshot in region.snapshots {
            for section in snapshot.sections.iter().flatten() {
                section.1.for_each_distinct(|biome| {
                    if let Some(slot) = program.slot_of(u16::from(biome))
                        && !slots.contains(&slot)
                    {
                        slots.push(slot);
                    }
                });
            }
        }
        let present = program.present(&slots);
        let starts = match &ctx.structures {
            Some(index) if index.places_in(&steps) => starts,
            _ => &[],
        };
        if starts.is_empty() && present[steps.clone()].iter().all(FixedBitSet::is_clear) {
            return;
        }

        let Some(terrain) = ctx.terrain.terrain.as_deref() else {
            return;
        };
        let router = &terrain.router;
        let origin = BlockPos::new(col.x * 16, router.noise.min_y, col.z * 16);
        let seed = decoration_seed(router.world_seed as i64, origin.x, origin.z);
        let clip = column_clip(col, &ctx.terrain.y_sections);
        let DecorationScratch { placer, pool } = decoration;
        let mut run = program.run(std::mem::take(pool));
        for step in steps {
            if let Some(index) = &ctx.structures {
                place_structures(index, program, &mut run, region, starts, step, clip, seed);
            }
            decorate(
                &present,
                step..step + 1,
                |step, index| program.chain(step, index),
                |biome, step, index| program.carries(biome, step, index),
                region,
                placer,
                origin,
                seed,
                |(step, index), region, rng, at| match program.generator_at(step, index) {
                    Some(generator) => {
                        let carries = |biome: u16| program.carries(biome, step, index);
                        generator.place(&mut run, region, rng, at, &carries)
                    }
                    None => false,
                },
            );
        }
        region.set_entities(run.spawns);
        *pool = run.scratch;
    }
}

pub fn merge_column(
    mut merged: FilledSnapshot,
    deltas: &[Arc<ColumnDelta>],
    predicates: &HeightmapPredicates,
    has_block_entity: Option<&StateMask>,
) -> FilledSnapshot {
    let _span = info_span!("world::column_merge").entered();
    let block_entities = std::mem::take(&mut merged.block_entities);
    merged
        .ticks
        .extend(deltas.iter().flat_map(|delta| delta.ticks.iter()).copied());
    let mut touched = [false; SectionPos::AREA];
    let mut any_touched = false;
    for &(cell, state) in deltas.iter().flat_map(|delta| &delta.writes) {
        let (slot, index) = (
            cell as usize / ColumnBlocks::SECTION_VOLUME,
            cell as usize % ColumnBlocks::SECTION_VOLUME,
        );
        if let Some(Some((blocks, _))) = merged.sections.get_mut(slot) {
            let local = LocalPos::from_index(index);

            blocks.0.set(
                local.x() as usize,
                local.y() as usize,
                local.z() as usize,
                state,
            );
            if let Some(column) =
                touched.get_mut(local.z() as usize * SectionPos::SIZE + local.x() as usize)
            {
                *column = true;
            }
            any_touched = true;
        }
    }
    if any_touched {
        match &mut merged.maps {
            Some(maps) => rebuild_column_heightmaps(
                maps,
                &merged.sections,
                &merged.y_sections,
                predicates,
                &touched,
            ),
            None => {
                merged.maps =
                    build_column_heightmaps(&merged.sections, &merged.y_sections, predicates);
            }
        }
    }
    merged.block_entities = settle_block_entities(
        block_entities
            .iter()
            .chain(deltas.iter().flat_map(|delta| delta.block_entities.iter())),
        &merged,
        has_block_entity,
    );
    merged.entities.extend(
        deltas
            .iter()
            .flat_map(|delta| delta.entities.iter())
            .cloned(),
    );
    merged
}

fn settle_block_entities<'a>(
    entities: impl Iterator<Item = &'a GeneratedBlockEntity>,
    merged: &FilledSnapshot,
    has_block_entity: Option<&StateMask>,
) -> Vec<GeneratedBlockEntity> {
    let mut settled: Vec<GeneratedBlockEntity> = Vec::new();
    for entity in entities {
        match settled
            .iter_mut()
            .find(|held| held.position() == entity.position())
        {
            Some(held) => *held = entity.clone(),
            None => settled.push(entity.clone()),
        }
    }
    if let Some(mask) = has_block_entity {
        settled.retain(|entity| {
            let at = entity.position();
            let local = LocalPos::from(at);
            merged
                .slot(at.y)
                .and_then(|slot| merged.sections.get(slot)?.as_ref())
                .is_some_and(|(blocks, _)| mask.contains(blocks.0.get_local(local).0 as usize))
        });
    }
    settled
}

pub fn run_region(
    ctx: &FillContext,
    snapshots: &RegionSnapshots,
    rung: usize,
    starts: &[(ColumnPos, Start)],
    scratch: &mut GenerationScratch,
) -> Vec<(ColumnPos, ColumnDelta)> {
    let (Some(program), Some(world)) = (ctx.features(), ctx.world.as_deref()) else {
        return Vec::new();
    };
    let centre = &snapshots[4];
    let _span = info_span!("world::column_run").entered();
    let GenerationScratch {
        column,
        decoration,
        cubes,
        ..
    } = scratch;
    column.reset(&centre.y_sections);
    column.unpack(&centre.sections);
    let mut region = ColumnRegion::new(snapshots, column, ctx, program, world, cubes);
    region.run(rung, starts, decoration);
    region.finish()
}
