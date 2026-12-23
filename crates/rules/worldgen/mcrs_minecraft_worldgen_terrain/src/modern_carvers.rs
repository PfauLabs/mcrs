use glam::IVec3;
use mcrs_minecraft_biome::climate::{
    EmptyParameterList, ParameterList, ParameterPoint, TargetPoint,
};
use mcrs_minecraft_block::definition::BlockDefinitions;
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_noise::sample_grid::GridStep;
use mcrs_minecraft_noise::sample_grid::SampleGrid;
use mcrs_minecraft_numeric::Divisor;
use mcrs_minecraft_random::legacy::LegacyRandom;
use mcrs_minecraft_resource_id::Id;
use mcrs_minecraft_value_provider::HeightContext;
use mcrs_minecraft_worldgen_aquifer::aquifer::{FluidField, point_barrier};
use mcrs_minecraft_worldgen_carver::beta::carve_beta_caves;
use mcrs_minecraft_worldgen_carver::config::CarverConfig;
use mcrs_minecraft_worldgen_carver::mask::CarvingMask;
use mcrs_minecraft_worldgen_carver::modern::carve_source_into;
use mcrs_minecraft_worldgen_carver::target::{Region, SOURCE_RADIUS, SingleColumn};
use mcrs_minecraft_worldgen_carver::water::WaterMask;
use mcrs_minecraft_worldgen_density::program::Workspace;
use mcrs_minecraft_worldgen_density_function::{CLIMATE_ROOTS, TEMPERATURE, VEGETATION};
use mcrs_minecraft_worldgen_density_router::NoiseRouter;
use mcrs_minecraft_worldgen_density_router::NoiseTerrain;
use mcrs_minecraft_worldgen_seed_map::BetaBiomes;
use mcrs_minecraft_worldgen_staging::ColumnBlocks;
use mcrs_voxel::ColumnPos;
use std::collections::HashMap;
use std::hash::Hash;
use std::num::{NonZeroU32, NonZeroUsize};
use std::sync::Arc;

pub struct CarverBiomeTable {
    biomes: SourceBiomes,
    width: Divisor<NonZeroU32>,
}

enum SourceBiomes {
    Climate(Box<ParameterList<Arc<[CarverConfig]>>>),
    Beta {
        biomes: BetaBiomes,
        land: Box<[Arc<[CarverConfig]>]>,
    },
}

impl SourceBiomes {
    fn carvers(&self, slot: u16) -> &[CarverConfig] {
        match self {
            SourceBiomes::Climate(table) => table
                .value(usize::from(slot))
                .map_or(&[], |carvers| &carvers[..]),
            SourceBiomes::Beta { land, .. } => land
                .get(usize::from(slot))
                .map_or(&[], |carvers| &carvers[..]),
        }
    }

    fn lists(&self) -> impl Iterator<Item = &Arc<[CarverConfig]>> {
        let (climate, beta) = match self {
            SourceBiomes::Climate(table) => (Some(table.values()), &[][..]),
            SourceBiomes::Beta { land, .. } => (None, &land[..]),
        };
        climate.into_iter().flatten().chain(beta)
    }
}

const TILE: i32 = 16;
const TILE_CELLS: Divisor<NonZeroU32> = Divisor::positive(TILE).unwrap();

fn root_at(values: &[f32], index: usize) -> f32 {
    values.get(index).copied().unwrap_or_default()
}

const SOURCE_TILE_STEP: GridStep = GridStep::of(IVec3::new(TILE, 1, TILE)).unwrap();
const TILE_SLOTS: usize = (TILE * TILE) as usize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SourceTileKey {
    pub x: i32,
    pub z: i32,
}

impl SourceTileKey {
    fn containing(source_x: i32, source_z: i32) -> Self {
        SourceTileKey {
            x: TILE_CELLS.floor_div(source_x),
            z: TILE_CELLS.floor_div(source_z),
        }
    }

    pub fn covering(span: ColumnSpan) -> impl Iterator<Item = SourceTileKey> {
        let low = Self::containing(span.min_x, span.min_z);
        let high = Self::containing(span.max_x, span.max_z);
        (low.x..=high.x).flat_map(move |x| (low.z..=high.z).map(move |z| SourceTileKey { x, z }))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ColumnSpan {
    pub min_x: i32,
    pub min_z: i32,
    pub max_x: i32,
    pub max_z: i32,
}

impl ColumnSpan {
    #[must_use]
    pub fn around(column: ColumnPos, reach: i32) -> Self {
        ColumnSpan {
            min_x: column.x.saturating_sub(reach),
            min_z: column.z.saturating_sub(reach),
            max_x: column.x.saturating_add(reach),
            max_z: column.z.saturating_add(reach),
        }
    }

    #[must_use]
    pub fn widened(self, reach: i32) -> Self {
        ColumnSpan {
            min_x: self.min_x.saturating_sub(reach),
            min_z: self.min_z.saturating_sub(reach),
            max_x: self.max_x.saturating_add(reach),
            max_z: self.max_z.saturating_add(reach),
        }
    }

    #[must_use]
    pub fn sources(self) -> Self {
        self.widened(SOURCE_RADIUS)
    }
}

#[derive(Clone)]
pub struct SourceTile([u16; TILE_SLOTS]);

impl SourceTile {
    pub(crate) fn empty() -> Self {
        SourceTile([0; TILE_SLOTS])
    }
}

#[derive(Clone, Default)]
pub struct SourceWindow {
    tiles: Vec<(SourceTileKey, SourceTile)>,
}

impl SourceWindow {
    pub fn push(&mut self, key: SourceTileKey, tile: SourceTile) {
        self.tiles.push((key, tile));
    }

    fn slot(&self, source_x: i32, source_z: i32) -> Option<u16> {
        let key = SourceTileKey::containing(source_x, source_z);
        let (_, tile) = self.tiles.iter().find(|(at, _)| *at == key)?;
        let at = TILE_CELLS.floor_mod(source_x) * TILE + TILE_CELLS.floor_mod(source_z);
        tile.0.get(usize::try_from(at).ok()?).copied()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CarverRegionPos {
    pub x: i32,
    pub z: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RegionSlot {
    pub region: CarverRegionPos,
    pub slot: usize,
}

pub const REGION_WIDTH: i32 = 2;
const REGION_CELLS: Divisor<NonZeroU32> = Divisor::positive(REGION_WIDTH).unwrap();

impl CarverBiomeTable {
    pub fn entry_count(&self) -> usize {
        self.biomes.lists().count()
    }

    pub fn runs(&self, kind: impl Fn(&CarverConfig) -> bool) -> bool {
        self.biomes.lists().any(|carvers| carvers.iter().any(&kind))
    }
}

impl CarverBiomeTable {
    pub fn from_climate<B: Copy + Eq + Hash>(
        climate: &ParameterList<B>,
        lookup: impl Fn(B) -> Arc<[CarverConfig]>,
    ) -> CarverBiomeTable {
        let mut resolved: HashMap<B, Arc<[CarverConfig]>> = HashMap::new();
        let values = climate.map_values(|&biome| {
            resolved
                .entry(biome)
                .or_insert_with(|| lookup(biome))
                .clone()
        });
        CarverBiomeTable {
            biomes: SourceBiomes::Climate(Box::new(values)),
            width: REGION_CELLS,
        }
    }

    pub fn from_entries<B: Clone + Eq + Hash>(
        entries: Vec<(ParameterPoint, B)>,
        lookup: impl Fn(&B) -> Arc<[CarverConfig]>,
    ) -> Result<CarverBiomeTable, EmptyParameterList> {
        let mut resolved = HashMap::new();
        let values = entries
            .into_iter()
            .map(|(point, biome)| {
                let carvers = resolved
                    .entry(biome.clone())
                    .or_insert_with(|| lookup(&biome))
                    .clone();
                (point, carvers)
            })
            .collect();
        Ok(CarverBiomeTable {
            biomes: SourceBiomes::Climate(Box::new(ParameterList::try_new(values)?)),
            width: REGION_CELLS,
        })
    }

    pub fn beta(biomes: &BetaBiomes, lookup: impl Fn(u8) -> Arc<[CarverConfig]>) -> Self {
        CarverBiomeTable {
            biomes: SourceBiomes::Beta {
                biomes: biomes.clone(),
                land: biomes.land().into_iter().map(lookup).collect(),
            },
            width: Divisor::ONE,
        }
    }

    #[must_use]
    pub fn with_region(mut self, width: i32) -> Option<Self> {
        let climate = matches!(self.biomes, SourceBiomes::Climate(_));
        if !climate || !(1..=Region::MAX_WIDTH).contains(&width) {
            return None;
        }
        self.width = Divisor::positive(width)?;
        Some(self)
    }

    #[must_use]
    pub fn width(&self) -> i32 {
        self.width.get()
    }

    #[must_use]
    pub fn region_of(&self, column: ColumnPos) -> RegionSlot {
        let cells = self.width;
        let width = cells.get();
        RegionSlot {
            region: CarverRegionPos {
                x: cells.floor_div(column.x),
                z: cells.floor_div(column.z),
            },
            slot: usize::try_from(cells.floor_mod(column.x) * width + cells.floor_mod(column.z))
                .unwrap_or_default(),
        }
    }

    #[must_use]
    pub fn region_columns(&self, region: CarverRegionPos) -> ColumnSpan {
        let width = self.width.get();
        ColumnSpan {
            min_x: region.x * width,
            min_z: region.z * width,
            max_x: region.x * width + width - 1,
            max_z: region.z * width + width - 1,
        }
    }

    fn carvers_of_source<'a>(
        &'a self,
        window: &SourceWindow,
        source_x: i32,
        source_z: i32,
    ) -> &'a [CarverConfig] {
        window
            .slot(source_x, source_z)
            .map_or(&[], |slot| self.biomes.carvers(slot))
    }

    pub fn source_tile(
        &self,
        router: &NoiseRouter,
        ws: &mut Workspace,
        key: SourceTileKey,
    ) -> SourceTile {
        let volume = SampleGrid::new(
            IVec3::new(TILE, 1, TILE),
            IVec3::new(key.x * TILE * 16, 0, key.z * TILE * 16),
            SOURCE_TILE_STEP,
        );
        let points = volume.len();
        let mut slots = [0u16; TILE_SLOTS];
        match &self.biomes {
            SourceBiomes::Climate(table) => {
                let mut values = vec![0.0f32; CLIMATE_ROOTS.len() * points];
                router.fill_climate(ws, &volume, &mut values);
                let mut cursor = table.cursor();
                for dx in 0..TILE {
                    for dz in 0..TILE {
                        let at = volume.index_unchecked(dx, 0, dz);
                        let root = |index: usize| root_at(&values, index * points + at);
                        let target =
                            TargetPoint::new(root(0), root(1), root(2), root(3), root(4), root(5));
                        if let Ok(slot) = u16::try_from(cursor.find_slot(target))
                            && let Some(cell) = slots.get_mut((dx * TILE + dz) as usize)
                        {
                            *cell = slot;
                        }
                    }
                }
            }
            SourceBiomes::Beta { biomes, .. } => {
                let roots = [TEMPERATURE, VEGETATION];
                let mut values = vec![0.0f32; roots.len() * points];
                router.fill_roots(ws, &volume, &roots, &mut values);
                for dx in 0..TILE {
                    for dz in 0..TILE {
                        let at = volume.index_unchecked(dx, 0, dz);
                        let (temperature, rain) =
                            (root_at(&values, at), root_at(&values, points + at));
                        let land = biomes.land_at(temperature, rain);
                        if let Some(cell) = slots.get_mut((dx * TILE + dz) as usize) {
                            *cell = land as u16;
                        }
                    }
                }
            }
        }
        SourceTile(slots)
    }

    #[cfg(test)]
    pub fn carvers_at_for_test(&self, target: TargetPoint) -> &[CarverConfig] {
        let SourceBiomes::Climate(table) = &self.biomes else {
            panic!("only a climate table answers a climate target");
        };
        table.find_value(target)
    }

    #[cfg(test)]
    pub fn carvers_of_source_for_test(
        &self,
        router: &NoiseRouter,
        ws: &mut Workspace,
        source_x: i32,
        source_z: i32,
    ) -> &[CarverConfig] {
        let key = SourceTileKey::containing(source_x, source_z);
        let mut window = SourceWindow::default();
        window.push(key, self.source_tile(router, ws, key));
        self.carvers_of_source(&window, source_x, source_z)
    }
}

#[derive(Clone)]
pub struct ModernCarverBlockIds {
    uncarvable: Box<[VoxelId]>,
}

impl ModernCarverBlockIds {
    pub fn resolve(
        blocks: &BlockDefinitions,
        uncarvable: impl IntoIterator<Item = Id<Block>>,
    ) -> Self {
        let uncarvable = uncarvable
            .into_iter()
            .filter_map(|id| blocks.blocks().get(id.index()))
            .flat_map(|entry| {
                (0..entry.state_count)
                    .filter_map(move |offset| entry.state_at(offset))
                    .map(|state| VoxelId::from(state.number()))
            })
            .collect();
        ModernCarverBlockIds { uncarvable }
    }

    #[inline]
    fn is_uncarvable(&self, state: VoxelId) -> bool {
        self.uncarvable.contains(&state)
    }
}

const PROTECTED_BLOCKS_ON_TOP: i32 = 7;

pub(crate) fn carving_mask(height: HeightContext) -> CarvingMask {
    let (bottom, top) = mask_range(height);
    CarvingMask::new(bottom, top)
}

fn mask_range(height: HeightContext) -> (i32, i32) {
    (
        height.min_y + 1,
        height.min_y + height.depth - 1 - PROTECTED_BLOCKS_ON_TOP,
    )
}

pub fn carve_sources(
    water: impl Fn() -> WaterMask,
    chunk_x: i32,
    chunk_z: i32,
    world_seed: i64,
    biomes: &CarverBiomeTable,
    window: &SourceWindow,
    height: HeightContext,
) -> CarvingMask {
    let mut mask = carving_mask(height);
    let no_water = WaterMask::default();
    let mut beta_water = None;

    for source_x in (chunk_x - SOURCE_RADIUS)..=(chunk_x + SOURCE_RADIUS) {
        for source_z in (chunk_z - SOURCE_RADIUS)..=(chunk_z + SOURCE_RADIUS) {
            let carvers = biomes.carvers_of_source(window, source_x, source_z);
            for (index, config) in carvers.iter().enumerate() {
                if matches!(config, CarverConfig::BetaCave) {
                    let seed = LegacyRandom::beta_chunk_seed(world_seed, source_x, source_z);
                    carve_beta_caves(
                        chunk_x,
                        chunk_z,
                        source_x,
                        source_z,
                        beta_water.get_or_insert_with(&water),
                        &mut mask,
                        &mut LegacyRandom::new(seed as u64),
                    );
                } else {
                    carve_source_into(
                        config,
                        index,
                        world_seed,
                        height,
                        &mut SingleColumn::new(chunk_x, chunk_z, &no_water, &mut mask),
                        source_x,
                        source_z,
                    );
                }
            }
        }
    }
    mask
}

pub(crate) fn carve_region(
    region: CarverRegionPos,
    world_seed: i64,
    biomes: &CarverBiomeTable,
    window: &SourceWindow,
    height: HeightContext,
) -> Box<[CarvingMask]> {
    let width = biomes.width();
    let columns = biomes.region_columns(region);
    let mut masks: Box<[CarvingMask]> = (0..width * width).map(|_| carving_mask(height)).collect();
    let Some(mut target) = usize::try_from(width)
        .ok()
        .and_then(NonZeroUsize::new)
        .and_then(|side| Region::new(columns.min_x, columns.min_z, side, &mut masks))
    else {
        return masks;
    };
    let sources = columns.sources();
    for source_x in sources.min_x..=sources.max_x {
        for source_z in sources.min_z..=sources.max_z {
            let carvers = biomes.carvers_of_source(window, source_x, source_z);
            for (index, config) in carvers.iter().enumerate() {
                carve_source_into(
                    config,
                    index,
                    world_seed,
                    height,
                    &mut target,
                    source_x,
                    source_z,
                );
            }
        }
    }
    masks
}

pub struct TerrainCarving<'a, 'f> {
    pub mask: &'a CarvingMask,
    pub ids: &'a ModernCarverBlockIds,
    pub fluid: &'a mut FluidField<'f>,
    pub terrain: &'a NoiseTerrain,
    pub ws: &'a mut Workspace,
    pub block_x: i32,
    pub block_z: i32,
}

impl<'a, 'f> TerrainCarving<'a, 'f> {
    pub fn new(
        mask: &'a CarvingMask,
        ids: &'a ModernCarverBlockIds,
        fluid: &'a mut FluidField<'f>,
        terrain: &'a NoiseTerrain,
        ws: &'a mut Workspace,
        chunk_x: i32,
        chunk_z: i32,
    ) -> Self {
        Self {
            mask,
            ids,
            fluid,
            terrain,
            ws,
            block_x: chunk_x * 16,
            block_z: chunk_z * 16,
        }
    }

    #[inline]
    pub fn is_carved(&self, x: i32, y: i32, z: i32) -> bool {
        self.mask.contains(x, y, z)
    }

    #[inline]
    #[must_use]
    pub fn highest_carved(&self, x: i32, z: i32, bottom: i32, top: i32) -> Option<i32> {
        self.mask.highest_carved(x, z, bottom, top)
    }

    pub fn substance(&mut self, x: i32, y: i32, z: i32, block: Option<VoxelId>) -> Option<VoxelId> {
        if !self.is_carved(x, y, z) || block.is_some_and(|block| self.ids.is_uncarvable(block)) {
            return None;
        }
        let mut barrier = point_barrier(self.terrain, self.ws);
        self.fluid
            .substance_settled(self.block_x + x, y, self.block_z + z, 0.0, &mut barrier)
    }
}

#[cfg(test)]
#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::too_many_arguments,
        reason = "independent inputs of one chunk's carving"
    )
)]
pub fn apply_modern_carvers(
    column: &mut ColumnBlocks,
    chunk_x: i32,
    chunk_z: i32,
    world_seed: i64,
    terrain: &NoiseTerrain,
    buffers: &mut crate::generation_planner::PlanBuffers,
    biomes: &CarverBiomeTable,
    height: HeightContext,
    ids: &ModernCarverBlockIds,
    fluid: &mut FluidField<'_>,
) {
    use crate::generation_planner::{ColumnCarving, GenerationPlanner, PlanCarving, PlanInputs};
    let inputs = PlanInputs {
        router: &terrain.router,
        world_seed,
        height,
        carving: PlanCarving::Regions(biomes),
        structures: None,
    };
    let plan =
        GenerationPlanner::default().plan_now(&inputs, ColumnPos::new(chunk_x, chunk_z), buffers);
    let mask = match plan.map(|plan| plan.carving) {
        Some(ColumnCarving::Mask(mask)) => mask,
        _ => carving_mask(height),
    };
    carve_unsurfaced(
        column,
        &mut TerrainCarving::new(
            &mask,
            ids,
            fluid,
            terrain,
            &mut buffers.ws,
            chunk_x,
            chunk_z,
        ),
    );
}

pub fn carve_unsurfaced(column: &mut ColumnBlocks, carving: &mut TerrainCarving<'_, '_>) {
    let router = &carving.terrain.router;
    let open = [
        VoxelId::default(),
        router.default_fluid_state,
        router.water_state,
        router.lava_state(),
    ];
    let mask = carving.mask;
    mask.visit(|x, z, bottom_y, top_y| {
        for y in (bottom_y..=top_y).rev() {
            let Some(state) = column.get(x, y, z) else {
                continue;
            };
            if open.contains(&state) {
                continue;
            }
            if let Some(substance) = carving.substance(x, y, z, Some(state)) {
                column.set(x, y, z, substance);
            }
        }
    });
}

pub fn whole_climate_space() -> ParameterPoint {
    let full = mcrs_minecraft_biome::climate::Parameter::span(-2.0, 2.0);
    ParameterPoint {
        temperature: full,
        humidity: full,
        continentalness: full,
        erosion: full,
        depth: full,
        weirdness: full,
        offset: 0,
    }
}

#[cfg(test)]
mod tests {
    use mcrs_minecraft_noise::sample_grid::GridStep;
    use mcrs_minecraft_volume::ColumnLayout;
    use mcrs_minecraft_worldgen_aquifer::aquifer_memory::AquiferMemory;
    use mcrs_minecraft_worldgen_fixtures::worldgen_dir;
    use std::sync::Arc;

    use mcrs_minecraft_chunk::VoxelId;
    use mcrs_minecraft_value_provider::HeightContext;
    use mcrs_minecraft_worldgen_aquifer::aquifer::point_barrier;
    use mcrs_minecraft_worldgen_aquifer::aquifer_cells::AquiferCells;
    use mcrs_minecraft_worldgen_carver::config::CarverConfig;
    use mcrs_minecraft_worldgen_density::program::Workspace;

    use crate::column_fluid_field;
    use crate::generation_planner::PlanBuffers;
    use crate::modern_carvers::{
        CarverBiomeTable, ColumnSpan, ModernCarverBlockIds, SourceTileKey, SourceWindow,
        apply_modern_carvers,
    };
    use mcrs_minecraft_biome::parameter_list::Preset;
    use mcrs_minecraft_registry_fixtures::corpus;
    use mcrs_minecraft_resource_id::Id;
    use mcrs_minecraft_worldgen_corpus_fixtures::support::build_settings_router;
    use mcrs_minecraft_worldgen_corpus_fixtures::support::carvers_of;
    use mcrs_minecraft_worldgen_key::registry_keys::Biome;
    use mcrs_minecraft_worldgen_seed_map::climate_target_at;
    use mcrs_minecraft_worldgen_staging::ColumnBlocks;
    use mcrs_voxel::ColumnPos;

    fn overworld_height() -> HeightContext {
        HeightContext {
            min_y: -64,
            depth: 384,
            sea_level: 63,
        }
    }

    fn layout() -> ColumnLayout {
        ColumnLayout::new(-4, 24).expect("the overworld extent")
    }

    fn horizontal() -> impl Iterator<Item = (i32, i32)> {
        (0..16).flat_map(|z| (0..16).map(move |x| (x, z)))
    }

    fn stone_column() -> (ColumnBlocks, VoxelId, VoxelId) {
        let mut column = ColumnBlocks::new(layout());
        let stone: VoxelId = corpus()
            .default_state("minecraft:stone")
            .unwrap()
            .number()
            .into();
        let bedrock: VoxelId = corpus()
            .default_state("minecraft:bedrock")
            .unwrap()
            .number()
            .into();
        for (index, section_y) in layout().section_ys().enumerate() {
            for y in 0..16 {
                for (x, z) in horizontal() {
                    let world_y = section_y * 16 + y;
                    let state = if world_y <= -60 { bedrock } else { stone };
                    column.set_in_section(index, x, y, z, state);
                }
            }
        }
        (column, stone, bedrock)
    }

    fn ids() -> ModernCarverBlockIds {
        ModernCarverBlockIds::resolve(corpus(), [corpus().id_of("minecraft:bedrock").unwrap()])
    }

    #[test]
    fn the_tiled_sources_match_point_sampling() {
        let router = build_settings_router("overworld", 12345).unwrap().router;
        let table = CarverBiomeTable::from_climate(Preset::Overworld.parameter_list(), |biome| {
            carvers_of(biome).unwrap()
        });
        let mut ws = Workspace::new();
        for (chunk_x, chunk_z) in [(0, 0), (-13, 7)] {
            let mut window = SourceWindow::default();
            let span = ColumnSpan::around(ColumnPos::new(chunk_x, chunk_z), 8);
            for key in SourceTileKey::covering(span) {
                window.push(key, table.source_tile(&router, &mut ws, key));
            }
            for source_x in (chunk_x - 8)..=(chunk_x + 8) {
                for source_z in (chunk_z - 8)..=(chunk_z + 8) {
                    let point = climate_target_at(&router, &mut ws, source_x * 4, 0, source_z * 4);
                    let expected = table.carvers_at_for_test(point);
                    let tiled = table.carvers_of_source(&window, source_x, source_z);
                    assert!(
                        std::ptr::eq(expected.as_ptr(), tiled.as_ptr()),
                        "source ({source_x}, {source_z}) of chunk ({chunk_x}, {chunk_z})"
                    );
                }
            }
        }
    }

    #[test]
    fn carving_an_overworld_column_frees_space_and_spares_bedrock() {
        let terrain = build_settings_router("overworld", 12345).unwrap();
        let table = CarverBiomeTable::from_climate(Preset::Overworld.parameter_list(), |biome| {
            carvers_of(biome).unwrap()
        });
        let block_ids = ids();
        let sections = layout();
        let mut plan_buffers = PlanBuffers::default();

        let mut fluid_ws = Workspace::new();
        let mut carved_columns = 0;
        for chunk_x in 0..3 {
            let (mut column, stone, bedrock) = stone_column();
            let mut cells = AquiferCells::default();
            apply_modern_carvers(
                &mut column,
                chunk_x,
                0,
                12345,
                &terrain,
                &mut plan_buffers,
                &table,
                overworld_height(),
                &block_ids,
                &mut column_fluid_field(
                    &terrain,
                    &mut cells,
                    &mut fluid_ws,
                    chunk_x * 16,
                    0,
                    &mut AquiferMemory::default(),
                ),
            );

            let mut oracle_cells = AquiferCells::default();
            let mut oracle_fluid_ws = Workspace::new();
            let mut oracle = column_fluid_field(
                &terrain,
                &mut oracle_cells,
                &mut oracle_fluid_ws,
                chunk_x * 16,
                0,
                &mut AquiferMemory::default(),
            );
            let mut oracle_ws = Workspace::new();
            let mut barrier = point_barrier(&terrain, &mut oracle_ws);
            let mut freed = 0;
            let heights = sections
                .section_ys()
                .enumerate()
                .flat_map(|(index, section_y)| (0..16).map(move |y| (index, section_y * 16 + y)));
            for (index, world_y) in heights {
                for (x, z) in horizontal() {
                    let state = column.get(x, world_y, z).unwrap();
                    if world_y <= -60 {
                        assert_eq!(state, bedrock, "bedrock carved at Y {world_y}");
                        continue;
                    }
                    if state == stone {
                        continue;
                    }
                    freed += 1;
                    let expected =
                        oracle.substance(chunk_x * 16 + x, world_y, z, 0.0, &mut barrier);
                    assert_eq!(
                        Some(state),
                        expected,
                        "wrong substance at Y {world_y} of section {index}"
                    );
                    assert!(
                        world_y <= -64 + 384 - 1 - 7,
                        "carved into the protected top at Y {world_y}"
                    );
                }
            }
            if freed > 0 {
                carved_columns += 1;
            }
        }
        assert!(carved_columns > 0, "three chunks carved nothing at all");
    }

    fn carvers_by_biome() -> (
        &'static mcrs_minecraft_registry_fixtures::Biomes,
        Vec<Arc<[CarverConfig]>>,
    ) {
        let biomes = mcrs_minecraft_registry_fixtures::corpus_biomes().unwrap();
        (
            biomes,
            (0..biomes.len())
                .map(|biome| {
                    mcrs_minecraft_worldgen_corpus_fixtures::support::carver_list(biome).unwrap()
                })
                .collect(),
        )
    }

    #[test]
    fn the_freeze_resolution_builds_the_dimension_tables() {
        use mcrs_minecraft_biome::climate::{Parameter, ParameterPoint};
        use mcrs_minecraft_worldgen_seed_map::MultiNoiseBiomeTable;

        let (biomes, carvers) = carvers_by_biome();
        let of_climate = |table: &MultiNoiseBiomeTable| {
            CarverBiomeTable::from_climate(table.climate(), |biome| {
                carvers.as_slice()[usize::from(biome)].clone()
            })
        };
        let of_entries = |entries| {
            CarverBiomeTable::from_entries(entries, |biome: &Id<Biome>| {
                carvers[biome.index()].clone()
            })
        };

        let overworld_climate = MultiNoiseBiomeTable::of_preset(Preset::Overworld, biomes)
            .expect("every overworld preset biome is in the corpus");
        let overworld = of_climate(&overworld_climate);
        assert_eq!(overworld.entry_count(), 7595);

        let nether_climate = MultiNoiseBiomeTable::of_preset(Preset::Nether, biomes)
            .expect("every nether preset biome is in the corpus");
        let nether = of_climate(&nether_climate);
        assert_eq!(nether.entry_count(), 5);
        let wastes = nether.carvers_at_for_test(mcrs_minecraft_biome::climate::TargetPoint::new(
            0.0, 0.0, 0.0, 0.0, 0.0, 0.0,
        ));
        assert_eq!(wastes.len(), 1, "the nether wastes run one carver");
        assert!(matches!(wastes[0], CarverConfig::Cave { .. }));

        let point = Parameter::point(0.0);
        let explicit = of_entries(vec![(
            ParameterPoint {
                temperature: point,
                humidity: point,
                continentalness: point,
                erosion: point,
                depth: point,
                weirdness: point,
                offset: 0,
            },
            mcrs_minecraft_registry_fixtures::biome_id(
                mcrs_minecraft_registry_fixtures::test_registries(),
                "minecraft:plains",
            )
            .unwrap(),
        )])
        .expect("an explicit list resolves");
        assert_eq!(explicit.entry_count(), 1);

        let empty = of_entries(vec![(
            ParameterPoint {
                temperature: point,
                humidity: point,
                continentalness: point,
                erosion: point,
                depth: point,
                weirdness: point,
                offset: 0,
            },
            mcrs_minecraft_registry_fixtures::biome_id(
                mcrs_minecraft_registry_fixtures::test_registries(),
                "minecraft:the_end",
            )
            .unwrap(),
        )])
        .unwrap();
        assert!(
            empty
                .carvers_at_for_test(mcrs_minecraft_biome::climate::TargetPoint::new(
                    0.0, 0.0, 0.0, 0.0, 0.0, 0.0
                ))
                .is_empty()
        );
    }

    #[test]
    fn a_beta_source_runs_the_carvers_of_its_palette_biome() {
        use glam::IVec3;
        use mcrs_minecraft_biome::source::BiomeSource;
        use mcrs_minecraft_noise::sample_grid::SampleGrid;
        use mcrs_minecraft_worldgen_density_function::{TEMPERATURE, VEGETATION};

        let router = mcrs_minecraft_worldgen_corpus_fixtures::support::build_beta_router()
            .unwrap()
            .router;
        let (source, _) =
            mcrs_minecraft_worldgen_corpus_fixtures::beta_surface::build_beta_biome_source()
                .unwrap();
        let BiomeSource::Beta { land_biomes, .. } = &source else {
            panic!("the helper builds a Beta source");
        };
        let cave: CarverConfig = serde_json::from_slice(
            &std::fs::read(worldgen_dir().join("carver/cave.json")).unwrap(),
        )
        .unwrap();
        let BiomeSource::Beta { lookup, .. } = &source else {
            panic!("the helper builds a Beta source");
        };
        let beta = mcrs_minecraft_worldgen_seed_map::BetaBiomes::new(land_biomes, lookup).unwrap();
        let table = CarverBiomeTable::beta(&beta, |biome| {
            let index = land_biomes
                .iter()
                .position(|id| id.number() == u16::from(biome))
                .unwrap();
            let mut config = cave.clone();
            let CarverConfig::Cave { probability, .. } = &mut config else {
                panic!("cave.json holds a cave carver");
            };
            *probability = index as f32 / 16.0;
            Arc::from([config])
        });

        let mut ws = Workspace::new();
        let mut seen = std::collections::BTreeSet::new();
        for source_x in (-64..64).step_by(7) {
            for source_z in (-64..64).step_by(5) {
                let volume = SampleGrid::new(
                    IVec3::ONE,
                    IVec3::new(source_x * 16, 0, source_z * 16),
                    GridStep::ONE,
                );
                let mut climate = [0.0f32; 2];
                router.fill_roots(&mut ws, &volume, &[TEMPERATURE, VEGETATION], &mut climate);
                let biome = source.beta_biome(climate[0], climate[1]);
                let index = land_biomes
                    .iter()
                    .position(|id| Some(*id) == biome)
                    .unwrap();
                let carvers =
                    table.carvers_of_source_for_test(&router, &mut ws, source_x, source_z);
                assert_eq!(
                    carvers[0].probability(),
                    Some(index as f32 / 16.0),
                    "source ({source_x}, {source_z})"
                );
                seen.insert(index);
            }
        }
        assert!(seen.len() > 1, "the sample crossed only one biome");
    }
}
