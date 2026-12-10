#![expect(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    reason = "the panics in this crate are not yet replaced by errors or by code that cannot panic"
)]
#![cfg_attr(
    test,
    expect(clippy::disallowed_types, reason = "test input is written as JSON")
)]

use crate::biome_upscale::upscale_biomes;
use crate::multi_noise_biomes::MultiNoiseBiomeTable;
use glam::IVec3;
use mcrs_minecraft_biome::source::{BetaLandBiome, BiomeSource, beta_biome_from_climate};
use mcrs_minecraft_biome::zoom::{FiddleCache, obfuscate_seed};
use mcrs_minecraft_block::definition::BlockDefinitions;
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_block_predicate::predicate::HeightmapName;
use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_chunk::palette::{BiomePalette, BlockPalette};
use mcrs_minecraft_heightmap::HeightmapKinds;
use mcrs_minecraft_noise::interval::Interval;
use mcrs_minecraft_noise::sample_grid::SampleGrid;
use mcrs_minecraft_random::Random;
use mcrs_minecraft_random::legacy::LegacyRandom;
use mcrs_minecraft_resource_id::NarrowError;
use mcrs_minecraft_worldgen::beard::{Beard, BeardScratch};
use mcrs_minecraft_worldgen_aquifer::aquifer::FluidField;
use mcrs_minecraft_worldgen_aquifer::aquifer_cells::AquiferCells;
use mcrs_minecraft_worldgen_aquifer::aquifer_memory::AquiferMemory;
use mcrs_minecraft_worldgen_aquifer::fluid_status::FluidStatus;
use mcrs_minecraft_worldgen_density::program::Workspace;
use mcrs_minecraft_worldgen_density_function::{FINAL_DENSITY, TEMPERATURE, VEGETATION};
use mcrs_minecraft_worldgen_density_router::ColumnSeeds;
use mcrs_minecraft_worldgen_density_router::NoiseRouter;
use mcrs_minecraft_worldgen_density_router::NoiseTerrain;
use mcrs_minecraft_worldgen_density_router::RouterKey;
use mcrs_minecraft_worldgen_density_router::{CELL_BOUNDS_SLACK, CellLattice};
use mcrs_minecraft_worldgen_key::registry_keys::BIOME;
use mcrs_voxel::{BlockStateId, ColumnPos};
use std::collections::HashMap;
use std::sync::Arc;

struct ChunkLattice {
    inputs: CellLattice,
}

struct PlaneColumn {
    rows: usize,
    values: Box<[f32]>,
}

#[derive(Default)]
pub(crate) struct LatticePlanes {
    owner: Option<RouterKey>,
    current: HashMap<i64, PlaneColumn>,
    previous: HashMap<i64, PlaneColumn>,
}

const KEPT_COLUMNS: usize = 2048;

impl LatticePlanes {
    fn retarget(&mut self, router: &NoiseRouter) {
        let owner = router.key();
        if self.owner != Some(owner) {
            self.owner = Some(owner);
            self.current.clear();
            self.previous.clear();
        }
    }

    fn get(&self, key: i64) -> Option<&PlaneColumn> {
        self.current.get(&key).or_else(|| self.previous.get(&key))
    }

    fn put(&mut self, key: i64, rows: usize, column: &[f32]) {
        if self.current.len() >= KEPT_COLUMNS {
            std::mem::swap(&mut self.current, &mut self.previous);
            self.current.clear();
        }
        self.current.insert(
            key,
            PlaneColumn {
                rows,
                values: column.into(),
            },
        );
    }

    fn holds_corner(&self, col: ColumnPos) -> bool {
        self.get(plane_key(col.x * 16, col.z * 16)).is_some()
    }

    fn held(&self, volume: &SampleGrid, borrowed: &[(i32, i32)]) -> Option<usize> {
        let rows = volume.size().y as usize;
        borrowed.iter().try_fold(rows, |low, &(x, z)| {
            let column = self.get(plane_key(volume.block_x(x), volume.block_z(z)))?;
            Some(low.min(column.rows))
        })
    }

    fn lend(
        &self,
        volume: &SampleGrid,
        borrowed: &[(i32, i32)],
        held: usize,
        lattice: &mut CellLattice,
    ) -> Option<()> {
        for &(x, z) in borrowed {
            let column = self.get(plane_key(volume.block_x(x), volume.block_z(z)))?;
            lattice.lend(x, z, &column.values, column.rows, held)?;
        }
        Some(())
    }
}

fn plane_key(node_x: i32, node_z: i32) -> i64 {
    (i64::from(node_x) << 32) | i64::from(node_z as u32)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum CellFill {
    Solid,
    Uniform(FluidStatus),
    Mixed,
}

fn chunk_cells(noise_router: &NoiseRouter, block_x: i32, block_z: i32) -> Option<SampleGrid> {
    let cell = noise_router.cell_size()?;
    if 16 % cell.x != 0 || 16 % cell.y != 0 || 16 % cell.z != 0 {
        return None;
    }
    let height = noise_router.noise.height.get() as i32;
    if noise_router.noise.min_y % 16 != 0 || height % 16 != 0 {
        return None;
    }
    Some(SampleGrid::new(
        IVec3::new(16 / cell.x, height / cell.y, 16 / cell.z),
        IVec3::new(block_x, noise_router.noise.min_y, block_z),
        cell,
    ))
}

fn cell_nodes(cells: &SampleGrid, rows: i32) -> SampleGrid {
    SampleGrid::new(
        IVec3::new(cells.size().x + 1, rows, cells.size().z + 1),
        cells.min_block(),
        cells.step_block(),
    )
}

impl ChunkLattice {
    fn fill(
        noise_router: &NoiseRouter,
        cells: &SampleGrid,
        beard: Option<&Beard>,
        fill: &mut FillBuffers,
        planes: &mut LatticePlanes,
    ) -> Self {
        let size = cells.size();
        let full = cell_nodes(cells, size.y + 1);
        planes.retarget(noise_router);
        let hint = borrowed_columns(&full)
            .filter_map(|(x, z)| planes.get(plane_key(full.block_x(x), full.block_z(z))))
            .map(|column| column.rows)
            .max()
            .map(|held| held as i32 - 1);
        let first_air =
            noise_router.final_density_first_air_row(&mut fill.ws, &full, hint, &mut fill.columns);
        let bearded = beard.and_then(|beard| {
            (first_air..size.y).rev().find(|&cell_y| {
                (0..size.z).any(|cell_z| {
                    (0..size.x).any(|cell_x| {
                        let world = IVec3::new(
                            cells.block_x(cell_x),
                            cells.block_y(cell_y),
                            cells.block_z(cell_z),
                        );
                        beard.intersects(&SampleGrid::dense(cells.step_block(), world))
                    })
                })
            })
        });
        let rows = bearded.map_or(first_air, |cell_y| cell_y + 1) + 1;
        let mut lattice = Self {
            inputs: CellLattice::default(),
        };
        lattice.compute(
            noise_router,
            cell_nodes(cells, rows.min(size.y + 1)),
            fill,
            planes,
        );
        lattice
    }

    fn holds(&self, cell_y: i32) -> bool {
        self.inputs.holds_cell_row(cell_y)
    }

    fn extend(
        &mut self,
        noise_router: &NoiseRouter,
        cells: &SampleGrid,
        fill: &mut FillBuffers,
        planes: &mut LatticePlanes,
    ) {
        self.compute(
            noise_router,
            cell_nodes(cells, cells.size().y + 1),
            fill,
            planes,
        );
    }

    fn compute(
        &mut self,
        noise_router: &NoiseRouter,
        volume: SampleGrid,
        fill: &mut FillBuffers,
        planes: &mut LatticePlanes,
    ) {
        let FillBuffers {
            ws, columns, block, ..
        } = fill;
        let (nx, nz) = (volume.size().x, volume.size().z);
        let inputs = &mut self.inputs;

        let borrowed = borrowed_columns(&volume).collect::<Vec<_>>();
        planes.retarget(noise_router);
        let (x_edge, z_edge) = borrowed.split_at((nz as usize).min(borrowed.len()));
        let held_x = planes.held(&volume, x_edge);
        let held_z = planes.held(&volume, z_edge);
        let filled = (held_x.is_some() || held_z.is_some()).then(|| {
            noise_router.reset_cell_lattice(inputs, &volume);
            if let Some(held) = held_x {
                planes.lend(&volume, x_edge, held, inputs)?;
            }
            if let Some(held) = held_z {
                planes.lend(&volume, z_edge, held, inputs)?;
            }
            let size_y = volume.size().y;
            let lattice = LatticeBlocks {
                noise_router,
                volume,
                columns,
            };
            lattice.fill(
                ws,
                block,
                IVec3::new(1, 0, 1),
                IVec3::new(nx - 1, size_y, nz - 1),
                inputs,
            )?;
            let held = held_x.map_or(0, |held| held as i32);
            if held < size_y {
                lattice.fill(
                    ws,
                    block,
                    IVec3::new(0, held, 0),
                    IVec3::new(1, size_y - held, nz),
                    inputs,
                )?;
            }
            let held = held_z.map_or(0, |held| held as i32);
            if held < size_y {
                lattice.fill(
                    ws,
                    block,
                    IVec3::new(1, held, 0),
                    IVec3::new(nx - 1, size_y - held, 1),
                    inputs,
                )?;
            }
            Some(())
        });
        if filled.flatten().is_none() {
            noise_router.fill_cell_inputs(ws, &volume, columns, inputs);
        }

        let mut column = Vec::new();
        for (x, z) in (0..nz)
            .map(|z| (nx - 1, z))
            .chain((0..nx - 1).map(|x| (x, nz - 1)))
        {
            if let Some(rows) = inputs.copy_column(x, z, &mut column) {
                planes.put(
                    plane_key(volume.block_x(x), volume.block_z(z)),
                    rows,
                    &column,
                );
            }
        }

        noise_router.pin_cell_lattice(ws, inputs);
    }

    fn classify(
        &self,
        noise_router: &NoiseRouter,
        at: IVec3,
        cell: &SampleGrid,
        fluid: &mut FluidField<'_>,
        fill: &mut FillBuffers,
    ) -> CellFill {
        if !self.holds(at.y) {
            return settle(cell, fluid);
        }
        let (min, max) = (cell.min_block(), cell.max_block());
        let air = noise_router
            .final_density_chain_bound(&self.inputs, at, min, max)
            .filter(|chain| chain.max() < -CELL_BOUNDS_SLACK);
        if let Some(chain) = air {
            return verdict(chain, cell, fluid);
        }
        self.inputs.corner_bounds(at, &mut fill.corners);
        let Some(bounds) =
            noise_router.final_density_cell_bounds(&fill.corners, min, max, &mut fill.cell_terms)
        else {
            return CellFill::Mixed;
        };
        match verdict(bounds, cell, fluid) {
            CellFill::Mixed => {}
            settled => return settled,
        }

        self.inputs
            .sampled_bounds(at, cell.size(), &mut fill.corners);
        let Some(bounds) =
            noise_router.final_density_cell_bounds(&fill.corners, min, max, &mut fill.cell_terms)
        else {
            return CellFill::Mixed;
        };
        verdict(bounds, cell, fluid)
    }
}

fn verdict(bounds: Interval, cell: &SampleGrid, fluid: &mut FluidField<'_>) -> CellFill {
    if bounds.min() > CELL_BOUNDS_SLACK {
        return CellFill::Solid;
    }
    if bounds.max() < -CELL_BOUNDS_SLACK {
        return settle(cell, fluid);
    }
    CellFill::Mixed
}

fn settle(cell: &SampleGrid, fluid: &mut FluidField<'_>) -> CellFill {
    match fluid.settle(cell.min_block(), cell.max_block()) {
        Some(status) => CellFill::Uniform(status),
        None => CellFill::Mixed,
    }
}

fn borrowed_columns(volume: &SampleGrid) -> impl Iterator<Item = (i32, i32)> {
    let (nx, nz) = (volume.size().x, volume.size().z);
    (0..nz).map(|z| (0, z)).chain((1..nx).map(|x| (x, 0)))
}

struct LatticeBlocks<'a> {
    noise_router: &'a NoiseRouter,
    volume: SampleGrid,
    columns: &'a ColumnSeeds,
}

impl LatticeBlocks<'_> {
    fn fill(
        &self,
        ws: &mut Workspace,
        block: &mut CellLattice,
        origin: IVec3,
        size: IVec3,
        target: &mut CellLattice,
    ) -> Option<()> {
        let volume = &self.volume;
        let part = SampleGrid::new(
            size,
            IVec3::new(
                volume.block_x(origin.x),
                volume.block_y(origin.y),
                volume.block_z(origin.z),
            ),
            volume.step_block(),
        );
        self.noise_router
            .fill_cell_inputs(ws, &part, self.columns, block);
        target.copy_block(block, origin)
    }
}

pub const NO_TOP: i32 = i32::MIN;

pub struct FilledColumn<'a> {
    pub biomes: Vec<BiomePalette>,
    pub tops: [i32; 256],
    pub material_surface: bool,
    pub fluid: FluidField<'a>,
}

#[derive(Default)]
struct FillBuffers {
    ws: Workspace,
    density: Vec<f32>,
    barrier: Vec<f32>,
    corners: Vec<Interval>,
    cell_terms: Vec<Interval>,
    columns: ColumnSeeds,
    block: CellLattice,
    beard_scratch: BeardScratch,
}

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::too_many_arguments,
        reason = "independent inputs of one column fill"
    )
)]
fn fill_column(
    column: &mut ColumnBlocks,
    block_x: i32,
    block_z: i32,
    terrain: &NoiseTerrain,
    tops: &mut [i32; 256],
    fluid: &mut FluidField<'_>,
    beard: Option<&Beard>,
    planes: &mut LatticePlanes,
) {
    let noise_router = &terrain.router;
    let default_block = noise_router.default_block_state;
    let mut fill = FillBuffers::default();

    let Some(cells) = chunk_cells(noise_router, block_x, block_z) else {
        return fill_column_dense(
            column, block_x, block_z, terrain, tops, fluid, beard, &mut fill,
        );
    };
    let mut lattice = ChunkLattice::fill(noise_router, &cells, beard, &mut fill, planes);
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
                let base = IVec3::new(cell_x * cell.x, world.y.rem_euclid(16), cell_z * cell.z);
                let grid = SampleGrid::dense(cell, world);
                let verdict = if beard.is_some_and(|beard| beard.reaches(&grid)) {
                    CellFill::Mixed
                } else {
                    lattice.classify(noise_router, at, &grid, fluid, &mut fill)
                };
                if verdict == CellFill::Mixed && !lattice.holds(cell_y) {
                    lattice.extend(noise_router, &cells, &mut fill, planes);
                }
                match verdict {
                    CellFill::Solid => {
                        fill_cell_box(column, index, base, cell, default_block);
                        record_tops(tops, base, cell, world.y + cell.y - 1);
                    }
                    CellFill::Uniform(status) => {
                        let height = (status.level - world.y).clamp(0, cell.y);
                        if height > 0 {
                            fill_cell_box(
                                column,
                                index,
                                base,
                                IVec3::new(cell.x, height, cell.z),
                                status.fluid,
                            );
                            record_tops(tops, base, cell, world.y + height - 1);
                        }
                    }
                    CellFill::Mixed => fill_blocks(
                        column, index, &grid, base, terrain, tops, fluid, beard, &mut fill,
                    ),
                }
            }
        }
    }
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
    fill: &mut FillBuffers,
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
    fill: &mut FillBuffers,
) {
    let noise_router = &terrain.router;
    let default_block = noise_router.default_block_state;
    let FillBuffers {
        ws,
        density,
        barrier,
        beard_scratch,
        ..
    } = fill;
    density.clear();
    density.resize(volume.len(), 0.0);
    noise_router.fill_final_density(ws, volume, density);
    if let Some(beard) = beard {
        beard.fill(volume, density, beard_scratch);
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

fn volume_barrier<'a>(
    terrain: &'a NoiseTerrain,
    ws: &'a mut Workspace,
    volume: &'a SampleGrid,
    barrier: &'a mut Vec<f32>,
) -> impl FnMut(i32, i32, i32) -> f64 + 'a {
    barrier.clear();
    let barrier_root = terrain.aquifer.as_ref().map(|aquifer| aquifer.barrier);
    move |bx: i32, by: i32, bz: i32| {
        let Some(root) = barrier_root else {
            return 0.0;
        };
        if barrier.is_empty() {
            barrier.resize(volume.len(), 0.0);
            terrain.router.fill_roots(ws, volume, &[root], barrier);
        }
        volume
            .index_of_block(bx, by, bz)
            .and_then(|at| barrier.get(at))
            .map_or(0.0, |&value| f64::from(value))
    }
}

fn column_block(
    default_block: VoxelId,
    density: f32,
    fluid: &mut FluidField<'_>,
    x: i32,
    y: i32,
    z: i32,
    barrier: &mut impl FnMut(i32, i32, i32) -> f64,
) -> VoxelId {
    if density > 0.0 {
        return default_block;
    }
    fluid
        .substance_settled(x, y, z, f64::from(density), barrier)
        .unwrap_or(default_block)
}

pub fn heightmap_kind(name: HeightmapName) -> HeightmapKinds {
    match name {
        HeightmapName::WorldSurfaceWg | HeightmapName::WorldSurface => HeightmapKinds::SURFACE,
        HeightmapName::OceanFloorWg | HeightmapName::OceanFloor => HeightmapKinds::SOLID,
        HeightmapName::MotionBlocking => HeightmapKinds::MOTION,
        HeightmapName::MotionBlockingNoLeaves => HeightmapKinds::NO_LEAVES,
    }
}

pub fn first_free_kind(name: HeightmapName) -> HeightmapKinds {
    match name {
        HeightmapName::WorldSurfaceWg | HeightmapName::WorldSurface => HeightmapKinds::SURFACE,
        _ => HeightmapKinds::SOLID,
    }
}

pub fn base_height(
    terrain: &NoiseTerrain,
    probe: &mut HeightProbe,
    opaque: impl Fn(VoxelId) -> bool,
    x: i32,
    z: i32,
    accessor_min_y: i32,
    accessor_height: i32,
) -> i32 {
    let ColumnStates { min_y, states } =
        base_column(terrain, probe, x, z, accessor_min_y, accessor_height);
    states
        .iter()
        .rposition(|state| opaque(*state))
        .map_or(min_y, |index| min_y + index as i32 + 1)
}

pub struct ColumnStates {
    pub min_y: i32,
    pub states: Vec<VoxelId>,
}

pub fn base_column(
    terrain: &NoiseTerrain,
    probe: &mut HeightProbe,
    x: i32,
    z: i32,
    accessor_min_y: i32,
    accessor_height: i32,
) -> ColumnStates {
    let HeightProbe {
        ws,
        lattice,
        aquifer: memory,
    } = probe;
    let router = &terrain.router;
    let min_y = router.noise.min_y.max(accessor_min_y);
    let height = (router.noise.min_y + router.noise.height.get() as i32)
        .min(accessor_min_y + accessor_height)
        - min_y;
    if height <= 0 {
        return ColumnStates {
            min_y,
            states: Vec::new(),
        };
    }
    let volume = SampleGrid::dense(IVec3::new(1, height, 1), IVec3::new(x, min_y, z));
    let mut density = vec![0.0f32; volume.len()];
    lattice.pin(router, ws, x, z);
    router.fill_roots(ws, &volume, &[FINAL_DENSITY], &mut density);
    let (min, max) = (
        IVec3::new(x, min_y, z),
        IVec3::new(x, min_y + height - 1, z),
    );
    let mut cells = AquiferCells::default();
    let mut fluid = FluidField::new(terrain, memory, &mut cells, min, max);
    let mut barrier_buffer = Vec::new();
    let mut barrier_at = volume_barrier(terrain, ws, &volume, &mut barrier_buffer);
    let mut states = vec![VoxelId(0); height as usize];
    for (y, (state, &value)) in states.iter_mut().zip(&density).enumerate().rev() {
        *state = column_block(
            router.default_block_state,
            value,
            &mut fluid,
            x,
            volume.block_y(y as i32),
            z,
            &mut barrier_at,
        );
    }
    fluid.keep_memory(memory);
    ColumnStates { min_y, states }
}

#[derive(Clone, Default)]
pub enum ColumnBiomes {
    #[default]
    None,
    MultiNoise(Arc<MultiNoiseBiomeTable>),
    Fixed(u8),
    Beta(BetaBiomes),
    TheEnd(EndBiomes<u8>),
}

#[derive(Clone)]
pub struct BetaBiomes {
    land: [u8; 11],
    lookup: Arc<[[BetaLandBiome; 64]; 64]>,
}

impl BetaBiomes {
    #[inline]
    pub fn biome_at(&self, temperature: f32, rain: f32) -> u8 {
        let biome = beta_biome_from_climate(&self.lookup, temperature, rain);
        self.land.get(biome as usize).copied().unwrap_or_default()
    }
}

impl ColumnBiomes {
    pub fn new(
        source: Option<&BiomeSource>,
        multi_noise: Option<Arc<MultiNoiseBiomeTable>>,
        end: Option<EndBiomes>,
    ) -> Result<Self, NarrowError> {
        Ok(match source {
            Some(BiomeSource::MultiNoise(_)) => multi_noise.map_or(Self::None, Self::MultiNoise),
            Some(BiomeSource::Fixed { biome }) => Self::Fixed(biome.narrow()?),
            Some(BiomeSource::Beta {
                land_biomes,
                lookup,
            }) => {
                let mut land = [0; 11];
                for (stored, biome) in land.iter_mut().zip(land_biomes) {
                    *stored = biome.narrow()?;
                }
                Self::Beta(BetaBiomes {
                    land,
                    lookup: Arc::clone(lookup),
                })
            }
            Some(BiomeSource::TheEnd) => match end {
                Some(end) => Self::TheEnd(end.try_map(narrow_biome_number)?),
                None => Self::None,
            },
            _ => Self::None,
        })
    }
}

fn narrow_biome_number(number: u16) -> Result<u8, NarrowError> {
    u8::try_from(number).map_err(|_| NarrowError {
        registry: BIOME.location().to_string(),
        id: number,
        bits: u8::BITS,
    })
}

fn column_biome_palettes(
    noise_router: &NoiseRouter,
    biomes: &ColumnBiomes,
    climate: Option<&ClimateBox>,
    block_x: i32,
    block_z: i32,
    y_sections: &[i32],
    fiddle: &mut FiddleCache,
) -> (Vec<BiomePalette>, bool) {
    match biomes {
        ColumnBiomes::MultiNoise(table) => {
            let palettes = multi_noise_palettes(
                noise_router,
                table,
                climate,
                block_x,
                block_z,
                y_sections,
                fiddle,
            );
            (palettes, true)
        }
        ColumnBiomes::Fixed(biome) => (
            vec![BiomePalette::homogeneous(*biome); y_sections.len()],
            true,
        ),
        ColumnBiomes::Beta(beta) => {
            let grid = beta_biome_grid(noise_router, beta, block_x, block_z);
            (
                upscale_column(grid.window(), noise_router, y_sections, fiddle),
                false,
            )
        }
        ColumnBiomes::TheEnd(end) => {
            let palettes = end_biome_grid(noise_router, end, block_x, block_z, y_sections)
                .map_or_else(Vec::new, |grid| {
                    upscale_column(grid.window(), noise_router, y_sections, fiddle)
                });
            (palettes, true)
        }
        ColumnBiomes::None => (vec![BiomePalette::default(); y_sections.len()], false),
    }
}

fn upscale_column(
    grid: BiomeWindow<'_>,
    noise_router: &NoiseRouter,
    y_sections: &[i32],
    fiddle: &mut FiddleCache,
) -> Vec<BiomePalette> {
    let zoom_seed = obfuscate_seed(noise_router.world_seed as i64);
    upscale_biomes(grid, zoom_seed, y_sections, fiddle)
}

pub fn multi_noise_palettes(
    noise_router: &NoiseRouter,
    table: &MultiNoiseBiomeTable,
    climate: Option<&ClimateBox>,
    block_x: i32,
    block_z: i32,
    y_sections: &[i32],
    fiddle: &mut FiddleCache,
) -> Vec<BiomePalette> {
    let upscale =
        |window: BiomeWindow<'_>| upscale_column(window, noise_router, y_sections, fiddle);
    with_column_window(
        noise_router,
        table,
        climate,
        block_x,
        block_z,
        y_sections,
        upscale,
    )
    .unwrap_or_default()
}

pub fn multi_noise_grid(
    noise_router: &NoiseRouter,
    table: &MultiNoiseBiomeTable,
    climate: Option<&ClimateBox>,
    block_x: i32,
    block_z: i32,
    y_sections: &[i32],
) -> Option<BiomeGrid> {
    let copy = BiomeGrid::from_window;
    with_column_window(
        noise_router,
        table,
        climate,
        block_x,
        block_z,
        y_sections,
        copy,
    )
}

fn with_column_window<R>(
    noise_router: &NoiseRouter,
    table: &MultiNoiseBiomeTable,
    climate: Option<&ClimateBox>,
    block_x: i32,
    block_z: i32,
    y_sections: &[i32],
    lend: impl FnOnce(BiomeWindow<'_>) -> R,
) -> Option<R> {
    if (block_x | block_z) & 15 != 0 {
        return None;
    }
    let col = ColumnPos::new(block_x >> 4, block_z >> 4);
    let (&first, &last) = (y_sections.first()?, y_sections.last()?);
    let spans_sections = |window: &BiomeWindow<'_>| {
        let volume = window.volume();
        volume.min_block().y == first * 16 && volume.size().y == (last - first + 1) * 4
    };
    let shared = climate.and_then(|climate| climate.window(col));
    if let Some(window) = shared.filter(spans_sections) {
        return Some(lend(window));
    }
    let alone = ClimateBox::sample(noise_router, table, [col], y_sections)?;
    Some(lend(alone.window(col)?))
}

pub fn beta_biome_grid(
    noise_router: &NoiseRouter,
    beta: &BetaBiomes,
    block_x: i32,
    block_z: i32,
) -> BiomeGrid {
    let volume = SampleGrid::new(
        IVec3::new(6, 1, 6),
        IVec3::new(block_x - 4, 0, block_z - 4),
        IVec3::new(4, 1, 4),
    );
    let points = volume.len();
    let mut values = vec![0.0f32; 2 * points];
    noise_router.fill_roots(
        &mut Workspace::new(),
        &volume,
        &[TEMPERATURE, VEGETATION],
        &mut values,
    );
    let (temperatures, rains) = values.split_at_checked(points).unwrap_or_default();
    let ids = (temperatures.iter().zip(rains))
        .map(|(&temperature, &rain)| beta.biome_at(temperature, rain))
        .collect();
    BiomeGrid { volume, ids }
}

pub fn beta_chunk_seed(world_seed: i64, chunk_x: i32, chunk_z: i32) -> i64 {
    let mut rng = LegacyRandom::new(world_seed as u64);
    let x_multiplier = rng.next_java_long() / 2 * 2 + 1;
    let z_multiplier = rng.next_java_long() / 2 * 2 + 1;
    i64::from(chunk_x)
        .wrapping_mul(x_multiplier)
        .wrapping_add(i64::from(chunk_z).wrapping_mul(z_multiplier))
        ^ world_seed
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
    caches: &mut ColumnCaches,
) -> Vec<Option<(BlockPalette, BiomePalette)>> {
    let mut column = ColumnBlocks::new(y_sections);
    let mut cells = AquiferCells::default();
    let filled = fill_column_dense_any(
        &mut column,
        section_x,
        section_z,
        y_sections,
        terrain,
        &mut cells,
        biomes,
        None,
        None,
        caches,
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
    caches: &mut ColumnCaches,
) -> FilledColumn<'a> {
    let block_x = section_x * 16;
    let block_z = section_z * 16;
    let (biomes, material_surface) = column_biome_palettes(
        &terrain.router,
        biomes,
        climate,
        block_x,
        block_z,
        y_sections,
        &mut caches.fiddle,
    );
    column.reset(y_sections);

    let mut tops = [NO_TOP; 256];
    let mut fluid = column_fluid_field(terrain, cells, block_x, block_z, &mut caches.aquifer);
    fill_column(
        column,
        block_x,
        block_z,
        terrain,
        &mut tops,
        &mut fluid,
        beard,
        &mut caches.planes,
    );
    fluid.keep_memory(&mut caches.aquifer);
    FilledColumn {
        biomes,
        tops,
        material_surface,
        fluid,
    }
}

pub fn column_fluid_field<'a>(
    terrain: &'a NoiseTerrain,
    cells: &'a mut AquiferCells,
    block_x: i32,
    block_z: i32,
    memory: &mut AquiferMemory,
) -> FluidField<'a> {
    let (min, max) = fill_bounds(&terrain.router, block_x, block_z, block_x, block_z);
    FluidField::new(terrain, memory, cells, min, max)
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
    block_x: i32,
    block_z: i32,
    terrain: &NoiseTerrain,
    land: &[[BetaLandBiome; 64]; 64],
    blocks: &BlockDefinitions,
    rng: &mut LegacyRandom,
) {
    let Some(beta) = terrain.beta.as_ref() else {
        return;
    };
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

    let mut ws = Workspace::new();
    let (temperatures, humidities) =
        noise_router.sample_beta_climate_grids(&mut ws, block_x, block_z);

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

pub mod block_state;
pub mod dimension_plan;
mod end_biome_grid;
pub use end_biome_grid::EndBiomes;
pub mod plan_error;
pub mod world_tables;
pub mod world_tables_error;
use end_biome_grid::end_biome_grid;
pub mod column_blocks;
mod column_caches;
pub use column_caches::ColumnCaches;
mod generation_scratch;
pub use generation_scratch::{DecorationScratch, GenerationScratch};
pub mod task;
pub mod template_names;
pub use column_blocks::ColumnBlocks;
mod generate_area;
mod ring_cubes;
pub use generate_area::generate_area;
pub use ring_cubes::RingCubes;
pub mod beta_caves;
pub use beta_caves::{BetaCaveBlockIds, apply_beta_carvers};
pub mod beta_ores;
mod biome_grid;
pub(crate) mod biome_upscale;
pub use biome_grid::BiomeGrid;
mod biome_window;
pub use biome_window::BiomeWindow;
mod climate_box;
pub use climate_box::ClimateBox;
mod feature_compile;
pub mod feature_program;
pub mod features;
pub mod generation_planner;
pub mod generator;
mod height_probe;
pub mod ids;
pub mod modern_carvers;
pub mod multi_noise_biomes;
pub mod probe_lattice;
pub mod resolver;
pub use height_probe::HeightProbe;
pub mod routers;
pub mod stages;
pub mod staging;
pub(crate) mod stored_biomes;
pub mod structures;
pub mod surface;
pub mod trees;
pub use beta_ores::{BetaOreBlockIds, place_all_ores};
pub use surface::{SurfaceIds, SurfaceStates, apply_material_surface, spans_dimension};

#[cfg(test)]
mod tests {
    use crate::end_biome_grid::tests::{IDS, ROUTER};
    use crate::stages::dimension_y_sections;
    use crate::{ColumnBiomes, column_biome_palettes};
    use mcrs_minecraft_biome::source::BiomeSource;
    use mcrs_minecraft_biome::zoom::FiddleCache;
    use std::collections::BTreeSet;

    #[test]
    fn an_end_column_near_the_origin_stores_the_end_alone() {
        let biomes = ColumnBiomes::new(Some(&BiomeSource::TheEnd), None, Some(IDS)).unwrap();
        let y_sections = dimension_y_sections(&ROUTER, 0, 16);
        let (palettes, _) = column_biome_palettes(
            &ROUTER,
            &biomes,
            None,
            0,
            0,
            &y_sections,
            &mut FiddleCache::default(),
        );
        let mut stored = BTreeSet::new();
        for palette in &palettes {
            palette.for_each_distinct(|biome| {
                stored.insert(biome);
            });
        }
        assert_eq!(stored, BTreeSet::from([1]));
    }

    use mcrs_minecraft_noise::interval::Interval;
    use mcrs_minecraft_noise::sample_grid::SampleGrid;
    use mcrs_minecraft_worldgen_aquifer::aquifer_cells::AquiferCells;
    use mcrs_minecraft_worldgen_aquifer::aquifer_memory::AquiferMemory;
    use mcrs_minecraft_worldgen_density_router::{CellLattice, ColumnSeeds};

    use crate::{
        CellFill, ChunkLattice, FillBuffers, LatticePlanes, cell_nodes, chunk_cells,
        column_fluid_field,
    };

    use mcrs_minecraft_worldgen_generator_fixtures::support::build_settings_router;

    #[test]
    fn a_lattice_node_does_not_depend_on_the_volume_around_it() {
        use glam::IVec3;

        let router = build_settings_router("overworld", 777).router;
        let cell = router.cell_size().expect("the router has a cell lattice");
        let mut fill = FillBuffers::default();
        let mut planes = LatticePlanes::default();
        let min_y = router.noise.min_y;
        let rows = router.noise.height.get() as i32 / cell.y + 1;

        let cells = chunk_cells(&router, 0, 0).expect("the router has a cell lattice");
        let mut whole = ChunkLattice::fill(&router, &cells, None, &mut fill, &mut planes);
        whole.extend(&router, &cells, &mut fill, &mut planes);
        let ws = &mut fill.ws;
        let part = SampleGrid::new(
            IVec3::new(4, rows, 4),
            IVec3::new(cell.x, min_y, cell.z),
            cell,
        );
        let mut alone = CellLattice::default();
        router.fill_cell_inputs(ws, &part, &ColumnSeeds::default(), &mut alone);

        let rows = rows as usize;
        let (mut here, mut there) = (Vec::new(), Vec::new());
        let mut compared = 0;
        for x in 0..4 {
            for z in 0..4 {
                alone
                    .copy_column(x, z, &mut here)
                    .expect("the lattice holds the column");
                whole
                    .inputs
                    .copy_column(x + 1, z + 1, &mut there)
                    .expect("the lattice holds the column");
                for (k, (here, there)) in here.chunks(rows).zip(there.chunks(rows)).enumerate() {
                    for (y, (here, there)) in here.iter().zip(there).enumerate() {
                        assert_eq!(
                            here.to_bits(),
                            there.to_bits(),
                            "wrapper {k} at node {x},{y},{z}"
                        );
                        compared += 1;
                    }
                }
            }
        }
        assert_eq!(compared, 4 * 4 * here.len());
    }

    fn lattice_values(lattice: &ChunkLattice, cells: &SampleGrid) -> Vec<f32> {
        let size = cells.size();
        let (mut all, mut column) = (Vec::new(), Vec::new());
        for z in 0..=size.z {
            for x in 0..=size.x {
                lattice
                    .inputs
                    .copy_column(x, z, &mut column)
                    .expect("the lattice holds the column");
                all.extend_from_slice(&column);
            }
        }
        all
    }

    #[test]
    fn a_lattice_borrowing_shorter_neighbour_planes_matches_a_lattice_filled_alone() {
        let router = build_settings_router("overworld", 845).router;
        let mut fill = FillBuffers::default();
        let mut planes = LatticePlanes::default();

        let cells = |x, z| chunk_cells(&router, x, z).expect("the router has a cell lattice");
        let west_cells = cells(0, 0);
        let mut west = ChunkLattice::fill(&router, &west_cells, None, &mut fill, &mut planes);
        west.compute(&router, cell_nodes(&west_cells, 3), &mut fill, &mut planes);
        let north_cells = cells(16, -16);
        let mut north = ChunkLattice::fill(&router, &north_cells, None, &mut fill, &mut planes);
        north.extend(&router, &north_cells, &mut fill, &mut planes);

        let here = cells(16, 0);
        let mut borrowing = ChunkLattice::fill(&router, &here, None, &mut fill, &mut planes);
        borrowing.extend(&router, &here, &mut fill, &mut planes);

        planes = LatticePlanes::default();
        let mut alone = ChunkLattice::fill(&router, &here, None, &mut fill, &mut planes);
        alone.extend(&router, &here, &mut fill, &mut planes);

        let (borrowing, alone) = (
            lattice_values(&borrowing, &here),
            lattice_values(&alone, &here),
        );
        assert_eq!(borrowing.len(), alone.len());
        let differing = borrowing
            .iter()
            .zip(&alone)
            .filter(|(left, right)| left.to_bits() != right.to_bits())
            .count();
        assert_eq!(
            differing, 0,
            "lattice nodes differ from the lattice filled alone"
        );
    }

    mod exhaustive {
        use super::*;
        use glam::{IVec2, IVec3};

        fn check_cell(
            label: &str,
            min: IVec3,
            chunk: IVec2,
            bound: Interval,
            verdict: CellFill,
            dense: &[f32],
        ) -> u64 {
            for &density in dense {
                assert!(
                    density >= bound.min() && density <= bound.max(),
                    "[{label}] cell at {min} of chunk {chunk}: density {density:e} outside the bound [{:e}, {:e}]",
                    bound.min(),
                    bound.max()
                );
            }
            match verdict {
                CellFill::Mixed => 0,
                CellFill::Solid => {
                    assert!(
                        dense.iter().all(|d| *d > 0.0),
                        "[{label}] cell at {min} settled solid but holds void"
                    );
                    1
                }
                CellFill::Uniform(_) => {
                    assert!(
                        dense.iter().all(|d| *d <= 0.0),
                        "[{label}] cell at {min} settled empty but holds substance"
                    );
                    1
                }
            }
        }

        #[test]
        fn a_cell_bound_contains_every_density_inside_it() {
            use mcrs_minecraft_worldgen_density_function::FINAL_DENSITY;

            const SIDE: i32 = 64;

            let terrain = build_settings_router("overworld", 845);
            let router = &terrain.router;
            let cell = router.cell_size().expect("the router has a cell lattice");
            let mut fill = FillBuffers::default();
            let mut planes = LatticePlanes::default();
            let mut memory = AquiferMemory::default();
            let mut dense = vec![0.0f32; (cell.x * cell.y * cell.z) as usize];
            let (mut cells, mut settled) = (0u64, 0u64);

            for (label, origin) in [("ocean", (0, 0)), ("inland", (40, 40))] {
                for i in 0..SIDE * SIDE {
                    let (cx, cz) = (origin.0 + i % SIDE, origin.1 + i / SIDE);
                    let chunk = chunk_cells(router, cx * 16, cz * 16)
                        .expect("the router has a cell lattice");
                    let mut lattice =
                        ChunkLattice::fill(router, &chunk, None, &mut fill, &mut planes);
                    lattice.extend(router, &chunk, &mut fill, &mut planes);
                    let mut aquifer = AquiferCells::default();
                    let mut fluid =
                        column_fluid_field(&terrain, &mut aquifer, cx * 16, cz * 16, &mut memory);
                    let size = chunk.size();
                    let lattice_cells = (0..size.z).flat_map(|z| {
                        (0..size.x).flat_map(move |x| (0..size.y).map(move |y| IVec3::new(x, y, z)))
                    });
                    for at in lattice_cells {
                        let min = IVec3::new(
                            chunk.block_x(at.x),
                            chunk.block_y(at.y),
                            chunk.block_z(at.z),
                        );
                        let volume = SampleGrid::dense(cell, min);
                        let verdict = lattice.classify(router, at, &volume, &mut fluid, &mut fill);
                        lattice.inputs.corner_bounds(at, &mut fill.corners);
                        let Some(bound) = router.final_density_cell_bounds(
                            &fill.corners,
                            min,
                            min + cell - 1,
                            &mut fill.cell_terms,
                        ) else {
                            continue;
                        };

                        router.fill_roots(&mut fill.ws, &volume, &[FINAL_DENSITY], &mut dense);

                        cells += 1;
                        let chunk = IVec2::new(cx, cz);
                        settled += check_cell(label, min, chunk, bound, verdict, &dense);
                    }
                }
            }
            println!("checked {cells} cells, {settled} of them settled");
            assert!(settled > 0, "no cell settled, so the bound went untested");
        }
    }
}
