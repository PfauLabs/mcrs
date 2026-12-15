use crate::chunk_lattice::{CellFill, DensityBuffers, KEPT_COLUMNS, LatticePlanes, chunk_cells};
use crate::terrain_column::{FillBuffers, FillWorker};
use glam::IVec3;
use mcrs_minecraft_biome::zoom::FiddleCache;
use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_chunk::voxel_palette::{BiomePalette, BlockPalette};
use mcrs_minecraft_noise::sample_grid::SampleGrid;
use mcrs_minecraft_worldgen::beard::Beard;
use mcrs_minecraft_worldgen_aquifer::aquifer::FluidField;
use mcrs_minecraft_worldgen_aquifer::aquifer_cells::AquiferCells;
use mcrs_minecraft_worldgen_aquifer::aquifer_memory::AquiferMemory;
use mcrs_minecraft_worldgen_density::program::Workspace;
use mcrs_minecraft_worldgen_density_router::{NoiseRouter, NoiseTerrain, RouterKey};
use mcrs_minecraft_worldgen_seed_map::BiomeBuffers;
use mcrs_minecraft_worldgen_seed_map::ClimateBox;
use mcrs_minecraft_worldgen_seed_map::{ColumnBiomes, column_biome_palettes};
use mcrs_minecraft_worldgen_seed_map::{column_block, volume_barrier};
use mcrs_minecraft_worldgen_staging::ColumnBlocks;
use mcrs_voxel::ColumnPos;

pub struct FillCache {
    owner: Option<RouterKey>,
    pub(crate) planes: LatticePlanes,
    pub(crate) aquifer: AquiferMemory,
    pub(crate) fiddle: FiddleCache,
}

impl Default for FillCache {
    fn default() -> Self {
        Self::with_capacity(KEPT_COLUMNS)
    }
}

impl FillCache {
    pub fn with_capacity(columns: usize) -> Self {
        Self {
            owner: None,
            planes: LatticePlanes::with_capacity(columns),
            aquifer: AquiferMemory::default(),
            fiddle: FiddleCache::default(),
        }
    }

    pub fn retarget(&mut self, router: &NoiseRouter) {
        let owner = router.key();
        if self.owner != Some(owner) {
            self.owner = Some(owner);
            self.planes.clear();
            self.aquifer.retarget(router);
        }
    }

    #[cfg_attr(
        mcrs_lint,
        expect(
            mcrs::too_many_arguments,
            reason = "independent inputs of one column fill"
        )
    )]
    fn fill_column(
        &mut self,
        column: &mut ColumnBlocks,
        block_x: i32,
        block_z: i32,
        terrain: &NoiseTerrain,
        tops: &mut [i32; 256],
        fluid: &mut FluidField<'_>,
        beard: Option<&Beard>,
        fill: &mut DensityBuffers,
    ) {
        self.retarget(&terrain.router);
        let noise_router = &terrain.router;
        let default_block = noise_router.default_block_state;

        let Some(cells) = chunk_cells(noise_router, block_x, block_z) else {
            return fill_column_dense(column, block_x, block_z, terrain, tops, fluid, beard, fill);
        };
        fill.fill_lattice(noise_router, &cells, beard, &mut self.planes);
        let cell = cells.step_block();

        for cell_z in 0..cells.size().z {
            for cell_x in 0..cells.size().x {
                for cell_y in (0..cells.size().y).rev() {
                    let at = IVec3::new(cell_x, cell_y, cell_z);
                    let world = IVec3::new(
                        cells.block_x(cell_x),
                        cells.block_y(cell_y),
                        cells.block_z(cell_z),
                    );
                    let Some(index) = column.section_index(world.y) else {
                        continue;
                    };
                    let base = IVec3::new(cell_x * cell.x, world.y & 15, cell_z * cell.z);
                    let grid = SampleGrid::dense(cell, world);
                    let verdict = if beard.is_some_and(|beard| beard.reaches(&grid)) {
                        CellFill::Mixed
                    } else {
                        fill.classify_cell(noise_router, at, &grid, fluid)
                    };
                    if verdict == CellFill::Mixed && !fill.holds_row(cell_y) {
                        fill.extend_lattice(noise_router, &cells, &mut self.planes);
                    }
                    match verdict {
                        CellFill::Solid => {
                            fill_cell_box(column, index, base, cell, default_block);
                            record_tops(tops, base, cell, world.y + cell.y - 1);
                        }
                        CellFill::Uniform(status) if status.level > world.y => {
                            let height = (status.level - world.y).clamp(0, cell.y);
                            fill_cell_box(
                                column,
                                index,
                                base,
                                IVec3::new(cell.x, height, cell.z),
                                status.fluid,
                            );
                            record_tops(tops, base, cell, world.y + height - 1);
                        }
                        CellFill::Uniform(_) => {}
                        CellFill::Mixed => fill_blocks(
                            column, index, &grid, base, terrain, tops, fluid, beard, fill,
                        ),
                    }
                }
            }
        }
    }

    #[must_use]
    pub fn warm_columns(&self, columns: impl IntoIterator<Item = ColumnPos>) -> usize {
        columns
            .into_iter()
            .filter(|col| self.planes.holds_corner(*col))
            .count()
    }
}

pub const NO_TOP: i32 = i32::MIN;

pub struct FilledColumn<'a> {
    pub biomes: Vec<BiomePalette>,
    pub tops: [i32; 256],
    pub material_surface: bool,
    pub fluid: FluidField<'a>,
}

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::too_many_arguments,
        reason = "independent inputs of one dense column fill"
    )
)]
fn fill_column_dense(
    column: &mut ColumnBlocks,
    block_x: i32,
    block_z: i32,
    terrain: &NoiseTerrain,
    tops: &mut [i32; 256],
    fluid: &mut FluidField<'_>,
    beard: Option<&Beard>,
    fill: &mut DensityBuffers,
) {
    let noise_router = &terrain.router;
    let noise_min_y = noise_router.noise.min_y;
    let noise_max_y = noise_min_y + noise_router.noise.height.get() as i32;
    for index in 0..column.y_sections().len() {
        let Some(&section_y) = column.y_sections().get(index) else {
            break;
        };
        let section_min_y = section_y * 16;
        if section_min_y >= noise_max_y || section_min_y + 16 <= noise_min_y {
            continue;
        }
        let volume = SampleGrid::dense(
            IVec3::splat(16),
            IVec3::new(block_x, section_min_y, block_z),
        );
        fill_blocks(
            column,
            index,
            &volume,
            IVec3::ZERO,
            terrain,
            tops,
            fluid,
            beard,
            fill,
        );
    }
}

fn record_tops(tops: &mut [i32; 256], base: IVec3, cell: IVec3, top: i32) {
    for z in base.z..base.z + cell.z {
        for x in base.x..base.x + cell.x {
            raise_top(tops, x, z, top);
        }
    }
}

fn raise_top(tops: &mut [i32; 256], x: i32, z: i32, top: i32) {
    if let Some(slot) = tops.get_mut((z * 16 + x) as usize) {
        *slot = (*slot).max(top);
    }
}

fn fill_cell_box(
    column: &mut ColumnBlocks,
    index: usize,
    base: IVec3,
    cell: IVec3,
    state: VoxelId,
) {
    column.fill_box_in_section(
        index,
        base.x,
        base.x + cell.x,
        base.y,
        base.y + cell.y,
        base.z,
        base.z + cell.z,
        state,
    );
}

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::too_many_arguments,
        reason = "independent inputs of one block fill"
    )
)]
fn fill_blocks(
    column: &mut ColumnBlocks,
    index: usize,
    volume: &SampleGrid,
    origin: IVec3,
    terrain: &NoiseTerrain,
    tops: &mut [i32; 256],
    fluid: &mut FluidField<'_>,
    beard: Option<&Beard>,
    fill: &mut DensityBuffers,
) {
    let noise_router = &terrain.router;
    let default_block = noise_router.default_block_state;
    let DensityBuffers {
        ws,
        density,
        barrier,
        beard_buffers,
        ..
    } = fill;
    density.clear();
    density.resize(volume.len(), 0.0);
    noise_router.fill_final_density(ws, volume, density);
    if let Some(beard) = beard {
        beard.fill(volume, density, beard_buffers);
    }
    let mut barrier_at = volume_barrier(terrain, ws, volume, barrier);
    let min = volume.min_block();
    let settled = fluid.settle(min, min + volume.size() - 1);
    for z in 0..volume.size().z {
        for x in 0..volume.size().x {
            for y in (0..volume.size().y).rev() {
                let Some(&value) = density.get(volume.index_unchecked(x, y, z)) else {
                    continue;
                };
                let (px, py, pz) = (origin.x + x, origin.y + y, origin.z + z);
                let world = IVec3::new(volume.block_x(x), volume.block_y(y), volume.block_z(z));
                let state = match settled {
                    Some(status) if value <= 0.0 => status.at(world.y),
                    _ => column_block(
                        default_block,
                        value,
                        fluid,
                        world.x,
                        world.y,
                        world.z,
                        &mut barrier_at,
                    ),
                };
                if state != VoxelId(0) {
                    column.set_in_section(index, px, py, pz, state);
                    raise_top(tops, px, pz, world.y);
                }
            }
        }
    }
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
    worker: &mut FillWorker,
) -> Vec<Option<(BlockPalette, BiomePalette)>> {
    let FillWorker { buffers, cache } = worker;
    let FillBuffers {
        column,
        density,
        fluid,
        climate,
        cells,
        ..
    } = buffers;
    let filled = fill_column_dense_any(
        column, section_x, section_z, y_sections, terrain, cells, biomes, None, None, cache,
        density, fluid, climate,
    );

    column.into_sections(&filled.biomes)
}

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::too_many_arguments,
        reason = "independent inputs of one dense fill"
    )
)]
pub fn fill_column_dense_any<'a>(
    column: &mut ColumnBlocks,
    section_x: i32,
    section_z: i32,
    y_sections: &[i32],
    terrain: &'a NoiseTerrain,
    cells: &'a mut AquiferCells,
    biomes: &ColumnBiomes,
    climate: Option<&ClimateBox>,
    beard: Option<&Beard>,
    cache: &mut FillCache,
    density: &mut DensityBuffers,
    fluid: &'a mut Workspace,
    biome_buffers: &mut BiomeBuffers,
) -> FilledColumn<'a> {
    let (biomes, material_surface) = column_biome_palettes(
        &terrain.router,
        biomes,
        climate,
        ColumnPos::new(section_x, section_z),
        y_sections,
        &mut cache.fiddle,
        biome_buffers,
    );
    let FilledBlocks { tops, fluid } = fill_column_blocks(
        column, section_x, section_z, y_sections, terrain, cells, beard, cache, density, fluid,
    );
    FilledColumn {
        biomes,
        tops,
        material_surface,
        fluid,
    }
}

pub struct FilledBlocks<'a> {
    pub tops: [i32; 256],
    pub fluid: FluidField<'a>,
}

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::too_many_arguments,
        reason = "independent inputs of one dense fill"
    )
)]
pub fn fill_column_blocks<'a>(
    column: &mut ColumnBlocks,
    section_x: i32,
    section_z: i32,
    y_sections: &[i32],
    terrain: &'a NoiseTerrain,
    cells: &'a mut AquiferCells,
    beard: Option<&Beard>,
    cache: &mut FillCache,
    density: &mut DensityBuffers,
    fluid: &'a mut Workspace,
) -> FilledBlocks<'a> {
    let block_x = section_x * 16;
    let block_z = section_z * 16;
    column.reset(y_sections);

    let mut tops = [NO_TOP; 256];
    let mut fluid = column_fluid_field(terrain, cells, fluid, block_x, block_z, &mut cache.aquifer);
    cache.fill_column(
        column, block_x, block_z, terrain, &mut tops, &mut fluid, beard, density,
    );
    fluid.keep_memory(&mut cache.aquifer);
    FilledBlocks { tops, fluid }
}

pub fn column_fluid_field<'a>(
    terrain: &'a NoiseTerrain,
    cells: &'a mut AquiferCells,
    ws: &'a mut Workspace,
    block_x: i32,
    block_z: i32,
    memory: &mut AquiferMemory,
) -> FluidField<'a> {
    let (min, max) = fill_bounds(&terrain.router, block_x, block_z, block_x, block_z);
    FluidField::new(terrain, memory, cells, ws, min, max)
}

pub fn cover_fill_group(
    terrain: &NoiseTerrain,
    columns: impl IntoIterator<Item = ColumnPos>,
    cells: &mut AquiferCells,
) {
    let mut columns = columns.into_iter();
    let Some(first) = columns.next() else {
        return;
    };
    let (low, high) = columns.fold((first, first), |(low, high), col| {
        (
            ColumnPos::new(low.x.min(col.x), low.z.min(col.z)),
            ColumnPos::new(high.x.max(col.x), high.z.max(col.z)),
        )
    });
    let (min, max) = fill_bounds(
        &terrain.router,
        low.x * 16,
        low.z * 16,
        high.x * 16,
        high.z * 16,
    );
    cells.cover(terrain, min, max);
}

fn fill_bounds(
    noise_router: &NoiseRouter,
    low_x: i32,
    low_z: i32,
    high_x: i32,
    high_z: i32,
) -> (IVec3, IVec3) {
    let min_y = noise_router.noise.min_y;
    (
        IVec3::new(low_x, min_y, low_z),
        IVec3::new(
            high_x + 15,
            min_y + noise_router.noise.height.get() as i32 - 1,
            high_z + 15,
        ),
    )
}
