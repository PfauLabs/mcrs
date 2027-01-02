use crate::beta_caves::{BetaCaveBlockIds, apply_beta_carvers};
use crate::chunk_lattice::DensityBuffers;
use crate::column_fill::FillCache;
use crate::generation_planner::{ColumnCarving, ColumnPlan};
use crate::modern_carvers::{TerrainCarving, carve_unsurfaced};
use crate::surface::{apply_material_surface, spans_dimension};
use crate::terrain_plan::{ColumnGenerator, TerrainContext};
use mcrs_minecraft_biome::source::{BetaLandBiome, beta_biome_from_climate};
use mcrs_minecraft_block::definition::BlockDefinitions;
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_chunk::voxel_palette::{BiomePalette, BlockPalette};
use mcrs_minecraft_heightmap::{
    HeightmapKinds, HeightmapPredicates, SectionLengthError, build_column_heightmaps,
    build_dense_heightmaps,
};
use mcrs_minecraft_random::Random;
use mcrs_minecraft_random::legacy::LegacyRandom;
use mcrs_minecraft_volume::ColumnLayout;
use mcrs_minecraft_worldgen::beard::Beard;
use mcrs_minecraft_worldgen_aquifer::aquifer_cells::AquiferCells;
use mcrs_minecraft_worldgen_density::program::Workspace;
use mcrs_minecraft_worldgen_density_router::NoiseTerrain;
use mcrs_minecraft_worldgen_seed_map::ColumnBiomes;
use mcrs_minecraft_worldgen_seed_map::{BiomeBuffers, ClimateBox, ClimateSampleError};
use mcrs_minecraft_worldgen_seed_map::{StructureIndex, extent};
use mcrs_minecraft_worldgen_staging::{ColumnBlocks, FilledSnapshot, TerrainHeightmaps};
use mcrs_minecraft_worldgen_surface::MaterialBuffers;
use mcrs_voxel::{BlockStateId, ColumnPos};
use tracing::info_span;

#[derive(Default)]
pub struct FillBuffers {
    pub(crate) density: DensityBuffers,
    pub(crate) fluid: Workspace,
    pub(crate) carve: Workspace,
    pub climate: BiomeBuffers,
    pub(crate) cells: AquiferCells,
    pub(crate) surface: MaterialBuffers,
}

#[derive(Default)]
pub struct FillWorker {
    pub buffers: FillBuffers,
    pub cache: FillCache,
}

#[derive(Default)]
pub struct FillGroup {
    pub climate: Option<ClimateBox>,
    pub cells: AquiferCells,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ColumnFillError {
    #[error(transparent)]
    Biomes(#[from] ClimateSampleError),
    #[error(transparent)]
    Heightmaps(#[from] SectionLengthError),
}

#[cfg_attr(
    feature = "telemetry-tracy",
    tracing::instrument(name = "world::column_gen", skip_all)
)]
pub fn generate_column(
    section_x: i32,
    section_z: i32,
    layout: ColumnLayout,
    terrain: &NoiseTerrain,
    biomes: &ColumnBiomes,
    column: &mut ColumnBlocks,
    worker: &mut FillWorker,
) -> Result<Vec<Option<(BlockPalette, BiomePalette)>>, ClimateSampleError> {
    let FillWorker { buffers, cache } = worker;
    let FillBuffers {
        density,
        fluid,
        climate,
        cells,
        ..
    } = buffers;
    let filled = cache.fill_column_dense_any(
        column, section_x, section_z, layout, terrain, cells, biomes, None, None, density, fluid,
        climate,
    )?;

    Ok(column.into_sections(&filled.biomes))
}

pub fn build_terrain_heightmaps(
    column: &ColumnBlocks,
    predicates: &HeightmapPredicates,
) -> Result<TerrainHeightmaps, SectionLengthError> {
    let set = build_dense_heightmaps(
        column.layout(),
        HeightmapKinds::SURFACE.union(HeightmapKinds::SOLID),
        |index| column.section_cells(index),
        predicates,
    )?;
    Ok(TerrainHeightmaps::new(set.surface.0, set.solid.0))
}

fn terrain_maps(
    ctx: &TerrainContext,
    column: &ColumnBlocks,
) -> Result<TerrainHeightmaps, SectionLengthError> {
    let _span = info_span!("world::column_terrain_maps").entered();
    build_terrain_heightmaps(column, &ctx.predicates)
}

fn beta_surface_and_caves(
    ctx: &TerrainContext,
    col: ColumnPos,
    column: &mut ColumnBlocks,
    carving: &ColumnCarving,
    ids: &BetaCaveBlockIds,
    lookup: &[[BetaLandBiome; 64]; 64],
    biomes: &mut BiomeBuffers,
) {
    let terrain = &*ctx.terrain;
    let climate = biomes.workspace();
    let mut rng = beta_surface_rng(col.x, col.z);
    apply_beta_surface(column, col, terrain, lookup, &ctx.blocks, &mut rng, climate);
    if let (Some(carvers), ColumnCarving::Window(window)) = (&ctx.program.carvers, carving) {
        let world_seed = terrain.router.world_seed as i64;
        let height = extent(&terrain.router);
        apply_beta_carvers(
            column, col.x, col.z, world_seed, carvers, window, height, ids,
        );
    }
}

fn column_beard(index: &StructureIndex, col: ColumnPos, plan: &ColumnPlan) -> Option<Beard> {
    let _beard = info_span!("world::column_beard").entered();
    index.beard_from(col, plan.adapting_starts.iter().map(|(_, start)| start))
}

pub fn fill_pooled(
    ctx: &TerrainContext,
    index: &StructureIndex,
    col: ColumnPos,
    plan: ColumnPlan,
    group: &mut FillGroup,
    column: &mut ColumnBlocks,
    worker: &mut FillWorker,
) -> Result<FilledSnapshot, ColumnFillError> {
    let FillGroup { climate, cells } = group;
    let FillWorker { buffers, cache } = worker;
    let FillBuffers {
        density,
        fluid,
        carve,
        climate: climate_ws,
        surface: surface_buffers,
        ..
    } = buffers;
    let _span = info_span!("world::column_load").entered();
    let layout = ctx.layout;

    let terrain = &*ctx.terrain;

    let beard = column_beard(index, col, &plan);
    let mut filled = {
        let _gen = info_span!("world::column_gen").entered();
        cache.fill_column_dense_any(
            column,
            col.x,
            col.z,
            layout,
            terrain,
            cells,
            &ctx.program.biomes,
            climate.as_ref(),
            beard.as_ref(),
            density,
            fluid,
            climate_ws,
        )
    }?;

    let router = &terrain.router;
    let modern_mask = match (&ctx.program.generator, &plan.carving) {
        (ColumnGenerator::Modern { .. }, ColumnCarving::Mask(mask)) => Some(mask),
        _ => None,
    };

    match &ctx.program.generator {
        ColumnGenerator::Beta { ids, lookup } => {
            beta_surface_and_caves(ctx, col, column, &plan.carving, ids, lookup, climate_ws);
        }
        ColumnGenerator::Modern {
            surface,
            carver_blocks,
            ..
        } => {
            let mut carving = modern_mask.map(|mask| {
                TerrainCarving::new(
                    mask,
                    carver_blocks,
                    &mut filled.fluid,
                    terrain,
                    carve,
                    col.x,
                    col.z,
                )
            });
            let surfaced = match (surface, ctx.material.as_deref()) {
                (Some((ids, states)), Some(material)) if filled.material_surface => {
                    debug_assert!(
                        spans_dimension(
                            layout,
                            router.noise.min_y,
                            router.noise.height.get() as i32
                        ),
                        "the descent needs the whole column, not the sections this dispatch owes"
                    );
                    apply_material_surface(
                        column,
                        col.x,
                        col.z,
                        &mut filled.tops,
                        &filled.biomes,
                        layout.min_section_y(),
                        router,
                        material,
                        ids,
                        states,
                        surface_buffers,
                        carving.as_mut(),
                    );
                    true
                }
                _ => false,
            };
            if !surfaced && let Some(carving) = carving.as_mut() {
                carve_unsurfaced(column, carving);
            }
        }
    }
    cache.keep_fluid(&filled.fluid);

    let terrain = terrain_maps(ctx, column)?;

    Ok(pack(ctx, col, column, &filled.biomes, terrain))
}

fn pack(
    ctx: &TerrainContext,
    col: ColumnPos,
    column: &ColumnBlocks,
    biomes: &[BiomePalette],
    terrain: TerrainHeightmaps,
) -> FilledSnapshot {
    let sections = column.into_sections(biomes);
    let maps = build_column_heightmaps(&sections, ctx.layout, &ctx.predicates);
    FilledSnapshot {
        col,
        layout: ctx.layout,
        sections,
        terrain,
        maps,
        block_entities: Vec::new(),
        entities: Vec::new(),
        ticks: Vec::new(),
    }
}

pub fn beta_surface_rng(chunk_x: i32, chunk_z: i32) -> LegacyRandom {
    LegacyRandom::large_feature_with_salt(0, chunk_x, chunk_z, 0)
}

pub fn apply_beta_surface(
    column: &mut ColumnBlocks,
    col: ColumnPos,
    terrain: &NoiseTerrain,
    land: &[[BetaLandBiome; 64]; 64],
    blocks: &BlockDefinitions,
    rng: &mut LegacyRandom,
    ws: &mut Workspace,
) {
    let Some(beta) = terrain.beta.as_ref() else {
        return;
    };
    let (block_x, block_z) = (col.x * 16, col.z * 16);
    let noise_router = &terrain.router;

    let voxel = |block: Block| VoxelId::from(blocks.default_state_of(block.id()).number());
    let strata = BetaStrata {
        sea_level: noise_router.sea_level,
        fluid: noise_router.default_fluid_state,
        stone: noise_router.default_block_state,
        bedrock: voxel(Block::Bedrock),
        sandstone: voxel(Block::Sandstone),
        gravel: voxel(Block::Gravel),
        ice: voxel(Block::Ice),
        sand: voxel(Block::Sand),
    };

    const D0: f64 = 0.03125;

    let (mut r, mut t) = ([0.0f32; 256], [0.0f32; 256]);
    let offset = [f64::from(block_x), f64::from(block_z), 0.0];
    beta.beach
        .fill_legacy_grid(&mut r, offset, [16, 16, 1], [D0, D0, 1.0]);
    beta.surface
        .fill_legacy_grid(&mut t, offset, [16, 16, 1], [D0 * 2.0, D0 * 2.0, D0 * 2.0]);

    let mut s = [0.0f32; 256];
    for x in 0..16i32 {
        for z in 0..16i32 {
            let (wx, wz) = (f64::from(block_x + x), f64::from(block_z + z));
            if let Some(cell) = s.get_mut((x * 16 + z) as usize) {
                *cell = beta.beach_flat.get(wx * D0, 0.0, wz * D0);
            }
        }
    }

    let (temperatures, humidities) = noise_router.sample_beta_climate_grids(ws, block_x, block_z);

    for z_local in 0..16i32 {
        for x_local in 0..16i32 {
            let idx = (x_local * 16 + z_local) as usize;

            let sandy = f64::from(grid_at(&r, idx)) + rng.next_f64() * 0.2 > 0.0;
            let gravelly = f64::from(grid_at(&s, idx)) + rng.next_f64() * 0.2 > 3.0;
            let depth = (f64::from(grid_at(&t, idx)) / 3.0 + 3.0 + rng.next_f64() * 0.25) as i32;

            let (temp, humidity) = (grid_at(&temperatures, idx), grid_at(&humidities, idx));
            let biome_land: BetaLandBiome = beta_biome_from_climate(land, temp, humidity);
            let (top, filler) = beta_surface_blocks(biome_land, blocks);
            let cover = BetaCover {
                sandy,
                gravelly,
                depth,
                top: VoxelId::from(top.number()),
                filler: VoxelId::from(filler.number()),
            };
            strata.lay(column, x_local, z_local, &cover, rng);

            let ice_y = strata.sea_level - 1;
            if temp < 0.5 && column.get(x_local, ice_y, z_local) == Some(strata.fluid) {
                column.set(x_local, ice_y, z_local, strata.ice);
            }
        }
    }
}

struct BetaCover {
    sandy: bool,
    gravelly: bool,
    depth: i32,
    top: VoxelId,
    filler: VoxelId,
}

struct BetaStrata {
    sea_level: i32,
    fluid: VoxelId,
    stone: VoxelId,
    bedrock: VoxelId,
    sandstone: VoxelId,
    gravel: VoxelId,
    ice: VoxelId,
    sand: VoxelId,
}

impl BetaStrata {
    fn lay(
        &self,
        column: &mut ColumnBlocks,
        x: i32,
        z: i32,
        cover: &BetaCover,
        rng: &mut LegacyRandom,
    ) {
        const AIR: VoxelId = VoxelId(0);
        let mut left = None;
        let (mut top, mut filler) = (cover.top, cover.filler);
        for y in (0i32..=127).rev() {
            if y <= rng.next_i32_bound(5) {
                column.set(x, y, z, self.bedrock);
                continue;
            }
            let Some(current) = column.get(x, y, z) else {
                continue;
            };
            if current == AIR {
                left = None;
            }
            if current != self.stone {
                continue;
            }
            match &mut left {
                None => {
                    if cover.depth <= 0 {
                        (top, filler) = (AIR, self.stone);
                    } else if (self.sea_level - 4..=self.sea_level + 1).contains(&y) {
                        (top, filler) = self.shore(cover);
                    }
                    if y < self.sea_level && top == AIR {
                        top = self.fluid;
                    }
                    left = (cover.depth != -1).then_some(cover.depth);
                    let place = if y >= self.sea_level - 1 { top } else { filler };
                    column.set(x, y, z, place);
                }
                Some(left) if *left > 0 => {
                    *left -= 1;
                    column.set(x, y, z, filler);
                    if *left == 0 && filler == self.sand {
                        *left = rng.next_i32_bound(4);
                        filler = self.sandstone;
                    }
                }
                Some(_) => {}
            }
        }
    }

    fn shore(&self, cover: &BetaCover) -> (VoxelId, VoxelId) {
        match (cover.sandy, cover.gravelly) {
            (true, _) => (self.sand, self.sand),
            (false, true) => (VoxelId(0), self.gravel),
            (false, false) => (cover.top, cover.filler),
        }
    }
}

fn grid_at(grid: &[f32; 256], index: usize) -> f32 {
    grid.get(index).copied().unwrap_or_default()
}

fn beta_surface_blocks(
    biome: BetaLandBiome,
    blocks: &BlockDefinitions,
) -> (BlockStateId, BlockStateId) {
    match biome {
        BetaLandBiome::Desert | BetaLandBiome::IceDesert => {
            let sand = blocks.default_state_of(Block::Sand.id());
            (sand, sand)
        }
        _ => {
            let grass = blocks.default_state_of(Block::GrassBlock.id());
            let dirt = blocks.default_state_of(Block::Dirt.id());
            (grass, dirt)
        }
    }
}

pub fn fill_group_climate<I>(
    ctx: &TerrainContext,
    columns: I,
    buffers: &mut BiomeBuffers,
) -> Result<Option<ClimateBox>, ColumnFillError>
where
    I: IntoIterator<Item = ColumnPos>,
    I::IntoIter: Clone,
{
    let ColumnBiomes::MultiNoise(table) = &ctx.program.biomes else {
        return Ok(None);
    };
    let terrain = &*ctx.terrain;
    let climate = ClimateBox::sample(&terrain.router, table, columns, ctx.layout, buffers)?;
    Ok(Some(climate))
}
