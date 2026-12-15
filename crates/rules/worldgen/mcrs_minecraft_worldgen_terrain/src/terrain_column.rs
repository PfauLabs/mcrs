use crate::beta_caves::{BetaCaveBlockIds, apply_beta_carvers};
use crate::chunk_lattice::DensityBuffers;
use crate::column_fill::FillCache;
use crate::generation_planner::{ColumnCarving, ColumnPlan};
use crate::modern_carvers::{TerrainCarving, carve_unsurfaced};
use crate::surface::{apply_material_surface, spans_dimension};
use crate::terrain_plan::{ColumnGenerator, TerrainContext};
use mcrs_minecraft_biome::source::{BetaLandBiome, BiomeSource, beta_biome_from_climate};
use mcrs_minecraft_block::definition::BlockDefinitions;
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_chunk::voxel_palette::{BiomePalette, BlockPalette};
use mcrs_minecraft_heightmap::{
    HeightmapKinds, HeightmapPredicates, build_column_heightmaps, build_dense_heightmaps,
};
use mcrs_minecraft_random::Random;
use mcrs_minecraft_random::legacy::LegacyRandom;
use mcrs_minecraft_worldgen::beard::Beard;
use mcrs_minecraft_worldgen_aquifer::aquifer_cells::AquiferCells;
use mcrs_minecraft_worldgen_density::program::Workspace;
use mcrs_minecraft_worldgen_density_router::NoiseTerrain;
use mcrs_minecraft_worldgen_seed_map::ColumnBiomes;
use mcrs_minecraft_worldgen_seed_map::{BiomeBuffers, ClimateBox, ClimateSampleError};
use mcrs_minecraft_worldgen_seed_map::{StructureIndex, extent};
use mcrs_minecraft_worldgen_staging::{
    ColumnBlocks, ColumnSource, FilledSnapshot, TerrainHeightmaps,
};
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
    #[error("a noise dimension has no noise router")]
    NoNoiseRouter,
    #[error("a Beta column generator has no Beta biome source")]
    NoBetaBiomeSource,
    #[error(transparent)]
    Biomes(#[from] ClimateSampleError),
}

#[cfg_attr(
    feature = "telemetry-tracy",
    tracing::instrument(name = "world::column_gen", skip_all)
)]
pub fn generate_column(
    section_x: i32,
    section_z: i32,
    y_sections: &[i32],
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
        column, section_x, section_z, y_sections, terrain, cells, biomes, None, None, density,
        fluid, climate,
    )?;

    Ok(column.into_sections(&filled.biomes))
}

pub fn build_terrain_heightmaps(
    column: &ColumnBlocks,
    predicates: &HeightmapPredicates,
) -> Option<TerrainHeightmaps> {
    let set = build_dense_heightmaps(
        column.y_sections(),
        HeightmapKinds::SURFACE.union(HeightmapKinds::SOLID),
        |index| column.section_cells(index),
        predicates,
    )?;
    Some(TerrainHeightmaps::new(set.surface.0, set.solid.0))
}

fn terrain_maps(ctx: &TerrainContext, column: &ColumnBlocks) -> Option<TerrainHeightmaps> {
    let _span = info_span!("world::column_terrain_maps").entered();
    build_terrain_heightmaps(column, &ctx.predicates)
}

fn beta_surface_and_caves(
    ctx: &TerrainContext,
    col: ColumnPos,
    column: &mut ColumnBlocks,
    terrain: &NoiseTerrain,
    carving: &ColumnCarving,
    ids: &BetaCaveBlockIds,
    biomes: &mut BiomeBuffers,
) -> Result<(), ColumnFillError> {
    let climate = biomes.workspace();
    let Some(BiomeSource::Beta { lookup, .. }) = ctx.biome.as_deref() else {
        return Err(ColumnFillError::NoBetaBiomeSource);
    };
    let mut rng = beta_surface_rng(col.x, col.z);
    apply_beta_surface(column, col, terrain, lookup, &ctx.blocks, &mut rng, climate);
    if let (Some(carvers), ColumnCarving::Window(window)) = (&ctx.program.carvers, carving) {
        let world_seed = terrain.router.world_seed as i64;
        let height = extent(&terrain.router);
        apply_beta_carvers(
            column, col.x, col.z, world_seed, carvers, window, height, ids,
        );
    }
    Ok(())
}

fn column_beard(
    index: Option<&StructureIndex>,
    col: ColumnPos,
    plan: &ColumnPlan,
) -> Option<Beard> {
    index.and_then(|index| {
        let _beard = info_span!("world::column_beard").entered();
        index.beard_from(col, plan.adapting_starts.iter().map(|(_, start)| start))
    })
}

pub fn fill_pooled(
    ctx: &TerrainContext,
    index: Option<&StructureIndex>,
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
    let y_sections = &ctx.y_sections;

    let terrain = ctx
        .terrain
        .as_deref()
        .ok_or(ColumnFillError::NoNoiseRouter)?;

    let beard = column_beard(index, col, &plan);
    let mut filled = {
        let _gen = info_span!("world::column_gen").entered();
        cache.fill_column_dense_any(
            column,
            col.x,
            col.z,
            y_sections,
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
        ColumnGenerator::Beta { ids } => {
            beta_surface_and_caves(ctx, col, column, terrain, &plan.carving, ids, climate_ws)?;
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
                            y_sections,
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
                        y_sections.first().copied().unwrap_or(0),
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

    let terrain = terrain_maps(ctx, column);

    Ok(pack(ctx, col, column, &filled.biomes, terrain))
}

fn pack(
    ctx: &TerrainContext,
    col: ColumnPos,
    column: &ColumnBlocks,
    biomes: &[BiomePalette],
    terrain: Option<TerrainHeightmaps>,
) -> FilledSnapshot {
    let sections = column.into_sections(biomes);
    let maps = build_column_heightmaps(&sections, &ctx.y_sections, &ctx.predicates);
    FilledSnapshot {
        col,
        y_sections: ctx.y_sections.clone(),
        sections,
        terrain,
        maps,
        source: ColumnSource::Generated,
        block_entities: Vec::new(),
        entities: Vec::new(),
        ticks: Vec::new(),
    }
}

pub fn beta_surface_rng(chunk_x: i32, chunk_z: i32) -> LegacyRandom {
    LegacyRandom::large_feature_with_salt(0, chunk_x, chunk_z, 0)
}

#[expect(
    clippy::too_many_lines,
    reason = "one pass keeps the draws on one random stream in order"
)]
#[expect(
    clippy::excessive_nesting,
    reason = "the depth cases share one random stream in one pass"
)]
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

    let sea_level = noise_router.sea_level;
    let default_fluid = noise_router.default_fluid_state;
    let stone = noise_router.default_block_state;
    let bedrock = VoxelId::from(blocks.default_state_of(Block::Bedrock.id()).number());
    let sandstone = VoxelId::from(blocks.default_state_of(Block::Sandstone.id()).number());
    let gravel = VoxelId::from(blocks.default_state_of(Block::Gravel.id()).number());
    let ice = VoxelId::from(blocks.default_state_of(Block::Ice.id()).number());
    let sand = VoxelId::from(blocks.default_state_of(Block::Sand.id()).number());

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

            let flag = f64::from(grid_at(&r, idx)) + rng.next_f64() * 0.2 > 0.0;
            let flag1 = f64::from(grid_at(&s, idx)) + rng.next_f64() * 0.2 > 3.0;
            let i1 = (f64::from(grid_at(&t, idx)) / 3.0 + 3.0 + rng.next_f64() * 0.25) as i32;

            let (temp, humidity) = (grid_at(&temperatures, idx), grid_at(&humidities, idx));
            let biome_land: BetaLandBiome = beta_biome_from_climate(land, temp, humidity);
            let (top_block, filler_block) = beta_surface_blocks(biome_land, blocks);
            let (top_block, filler_block) = (
                VoxelId::from(top_block.number()),
                VoxelId::from(filler_block.number()),
            );

            let mut j1: i32 = -1;
            let mut b1 = top_block;
            let mut b2 = filler_block;
            let air = VoxelId(0);

            for k1 in (0i32..=127).rev() {
                if k1 <= rng.next_i32_bound(5) {
                    column.set(x_local, k1, z_local, bedrock);
                } else {
                    let current_id = column.get(x_local, k1, z_local);

                    let current_id = match current_id {
                        Some(id) => id,
                        None => continue,
                    };

                    if current_id == air {
                        j1 = -1;
                    } else if current_id == stone {
                        if j1 == -1 {
                            if i1 <= 0 {
                                b1 = air;
                                b2 = stone;
                            } else if k1 >= sea_level - 4 && k1 <= sea_level + 1 {
                                b1 = top_block;
                                b2 = filler_block;
                                if flag1 {
                                    b1 = air;
                                }
                                if flag1 {
                                    b2 = gravel;
                                }
                                if flag {
                                    b1 = sand;
                                }
                                if flag {
                                    b2 = sand;
                                }
                            }

                            if k1 < sea_level && b1 == air {
                                b1 = default_fluid;
                            }

                            j1 = i1;
                            let place = if k1 >= sea_level - 1 { b1 } else { b2 };
                            column.set(x_local, k1, z_local, place);
                        } else if j1 > 0 {
                            j1 -= 1;
                            column.set(x_local, k1, z_local, b2);
                            if j1 == 0 && b2 == sand {
                                j1 = rng.next_i32_bound(4);
                                b2 = sandstone;
                            }
                        }
                    }
                }
            }

            if temp < 0.5 {
                let ice_y = sea_level - 1;
                if column.get(x_local, ice_y, z_local) == Some(default_fluid) {
                    column.set(x_local, ice_y, z_local, ice);
                }
            }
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
    let terrain = ctx
        .terrain
        .as_deref()
        .ok_or(ColumnFillError::NoNoiseRouter)?;
    let climate = ClimateBox::sample(&terrain.router, table, columns, &ctx.y_sections, buffers)?;
    Ok(Some(climate))
}
