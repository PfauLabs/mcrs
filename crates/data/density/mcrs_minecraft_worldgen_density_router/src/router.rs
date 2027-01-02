use crate::cell::CellBounds;
use crate::cell_lattice::{CellLattice, JitBuffers};
use crate::column_bound::ColumnBound;
use crate::column_seeds::ColumnSeeds;
use crate::router_key::RouterKey;
use crate::spawn_targets::{SpawnTargetRoots, SpawnTargets};
use glam::{IVec3, UVec3};
use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_noise::interval::Interval;
use mcrs_minecraft_noise::sample_grid::GridStep;
use mcrs_minecraft_noise::sample_grid::SampleGrid;
use mcrs_minecraft_noise::stack::{NoiseStack, Octave};
#[cfg(feature = "jit")]
use mcrs_minecraft_worldgen_density::density_node::NodeId;
use mcrs_minecraft_worldgen_density::noise_node::SamplerId;
use mcrs_minecraft_worldgen_density::program::{Gather, Program, Workspace};
use mcrs_minecraft_worldgen_density::program_error::ScheduleError;
use mcrs_minecraft_worldgen_density_function::{
    CLIMATE_ROOTS, FINAL_DENSITY, NoiseGeneratorSettings, NoiseSettings, TEMPERATURE, VEGETATION,
};
#[cfg(feature = "jit")]
use mcrs_minecraft_worldgen_density_jit::{BlockJit, CellJit};
#[cfg(feature = "jit")]
use mcrs_minecraft_worldgen_density_jit_emit::CellGeometry;
use std::num::NonZeroUsize;

#[cfg(feature = "jit")]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct JitKernels {
    pub cell_inputs: bool,
    pub final_density: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RouterBlocks {
    pub default_block: VoxelId,
    pub default_fluid: VoxelId,
    pub water: VoxelId,
    pub lava: VoxelId,
}

pub struct NoiseRouter {
    program: Program,
    pub sea_level: i32,
    pub noise: NoiseSettings,
    pub world_seed: u64,
    pub default_block_state: VoxelId,
    pub default_fluid_state: VoxelId,
    pub water_state: VoxelId,
    pub(crate) lava_state: VoxelId,
    cell_bounds: CellBounds,
    column_bound: Option<ColumnBound>,
    climate: Option<Gather>,
    spawn_targets: Option<SpawnTargets>,
    #[cfg(feature = "jit")]
    cell_jit: Option<CellJit>,
    #[cfg(feature = "jit")]
    block_jit: Option<BlockJit>,
}

impl NoiseRouter {
    pub(crate) fn new(
        mut program: Program,
        settings: &NoiseGeneratorSettings,
        world_seed: u64,
        blocks: RouterBlocks,
        spawn_targets: SpawnTargetRoots,
    ) -> Result<Self, ScheduleError> {
        let cell_bounds = CellBounds::new(&program, program.root_node(FINAL_DENSITY));
        let key = RouterKey::new(world_seed);
        let column_bound = cell_bounds
            .chain_input()
            .map(|input| ColumnBound::new(&mut program, key, input, &cell_bounds))
            .transpose()?
            .flatten();
        let climate = program.gather(&CLIMATE_ROOTS.map(|root| program.root_node(root)))?;
        let spawn_targets = SpawnTargets::new(&mut program, spawn_targets)?;
        Ok(Self {
            program,
            sea_level: settings.sea_level,
            noise: settings.noise,
            world_seed,
            default_block_state: blocks.default_block,
            default_fluid_state: blocks.default_fluid,
            water_state: blocks.water,
            lava_state: blocks.lava,
            cell_bounds,
            column_bound,
            climate,
            spawn_targets,
            #[cfg(feature = "jit")]
            cell_jit: None,
            #[cfg(feature = "jit")]
            block_jit: None,
        })
    }

    #[must_use]
    pub fn has_spawn_target(&self) -> bool {
        self.spawn_targets.is_some()
    }

    pub fn spawn_target_distance(
        &self,
        ws: &mut Workspace,
        at: IVec3,
        values: &mut Vec<f32>,
    ) -> Option<i64> {
        let targets = self.spawn_targets.as_ref()?;
        Some(targets.distance(&self.program, ws, at, values))
    }

    #[must_use]
    pub fn lava_state(&self) -> VoxelId {
        self.lava_state
    }

    #[must_use]
    pub fn key(&self) -> RouterKey {
        RouterKey::new(self.world_seed)
    }

    #[must_use]
    #[inline]
    pub fn root_cell_bounds(&self, root: usize) -> CellBounds {
        CellBounds::new(&self.program, self.program.root_node(root))
    }

    #[inline]
    #[must_use]
    pub fn sampler(&self, sampler: SamplerId) -> Option<&NoiseStack<Octave>> {
        self.program.sampler(sampler)
    }
}

impl NoiseRouter {
    pub fn fill_roots(
        &self,
        ws: &mut Workspace,
        volume: &SampleGrid,
        roots: &[usize],
        out: &mut [f32],
    ) {
        let Some(rows) = NonZeroUsize::new(volume.point_count()) else {
            return;
        };
        let mut rest = &mut *out;
        let out_rows = core::iter::from_fn(|| rest.split_off_mut(..rows.get()));
        for (row, &root) in out_rows.zip(roots) {
            self.program.fill(ws, volume, root, row);
        }
    }

    pub fn fill_climate(&self, ws: &mut Workspace, volume: &SampleGrid, out: &mut [f32]) {
        match &self.climate {
            Some(gather) => self.program.fill_gathered(ws, volume, gather, out),
            None => self.fill_roots(ws, volume, &CLIMATE_ROOTS, out),
        }
    }

    #[inline]
    pub fn fill_inputs_of(
        &self,
        bounds: &CellBounds,
        ws: &mut Workspace,
        volume: &SampleGrid,
        lattice: &mut CellLattice,
    ) {
        bounds.reset_lattice(lattice, volume);
        bounds.fill_inputs(&self.program, ws, lattice);
    }

    #[inline]
    pub fn reset_cell_lattice(&self, lattice: &mut CellLattice, volume: &SampleGrid) {
        self.cell_bounds.reset_lattice(lattice, volume);
    }

    pub fn fill_cell_inputs(
        &self,
        ws: &mut Workspace,
        volume: &SampleGrid,
        seeds: &ColumnSeeds,
        lattice: &mut CellLattice,
        jit: &mut JitBuffers,
    ) {
        self.cell_bounds.reset_lattice(lattice, volume);
        #[cfg(not(feature = "jit"))]
        let _ = jit;
        #[cfg(feature = "jit")]
        if self.fill_cell_inputs_jit(ws, seeds, lattice, jit) {
            return;
        }
        let seeded = self
            .column_bound
            .as_ref()
            .is_some_and(|bound| bound.fill_inputs(&self.program, ws, seeds, lattice));
        if !seeded {
            self.cell_bounds.fill_inputs(&self.program, ws, lattice);
        }
    }

    #[cfg(feature = "jit")]
    pub fn compile_jit(&mut self) -> JitKernels {
        let geometry = self
            .cell_size()
            .and_then(|cell| CellGeometry::new(cell, self.noise.min_y, self.noise.height.get()));
        let Some(geometry) = geometry else {
            return JitKernels::default();
        };
        let final_density = self.program.root_node(FINAL_DENSITY);
        self.block_jit = BlockJit::compile(&self.program, final_density, geometry);
        self.cell_jit = self.cell_bounds.compile_jit(&mut self.program, geometry);
        JitKernels {
            cell_inputs: self.cell_jit.is_some(),
            final_density: self.block_jit.is_some(),
        }
    }

    pub fn fill_final_density(&self, ws: &mut Workspace, volume: &SampleGrid, out: &mut [f32]) {
        #[cfg(feature = "jit")]
        if let Some(block) = &self.block_jit
            && block.fill(&self.program, ws, volume, out)
        {
            return;
        }
        self.program.fill(ws, volume, FINAL_DENSITY, out);
    }

    #[cfg(feature = "jit")]
    fn fill_cell_inputs_jit(
        &self,
        ws: &mut Workspace,
        seeds: &ColumnSeeds,
        lattice: &mut CellLattice,
        jit: &mut JitBuffers,
    ) -> bool {
        let Some(cell) = &self.cell_jit else {
            return false;
        };
        let seed = |node: NodeId, plane: &SampleGrid, row: &mut [f32]| {
            self.column_bound
                .as_ref()?
                .copy_row(seeds, node, plane, row)
        };
        lattice.fill_jit(cell, &self.program, ws, jit, seed)
    }

    pub fn pin_cell_lattice(&self, ws: &mut Workspace, lattice: &CellLattice) {
        self.cell_bounds.pin(&self.program, ws, lattice);
    }

    pub fn pin_lattice_of(&self, bounds: &CellBounds, ws: &mut Workspace, lattice: &CellLattice) {
        bounds.pin(&self.program, ws, lattice);
    }

    #[inline]
    pub fn cell_size(&self) -> Option<GridStep> {
        self.cell_bounds.cell_size()
    }

    pub fn final_density_chain_bound(
        &self,
        lattice: &CellLattice,
        at: IVec3,
        min: IVec3,
        max: IVec3,
    ) -> Option<Interval> {
        self.cell_bounds
            .chain_bound(&self.program, lattice, at, min, max)
    }

    pub fn final_density_first_air_row(
        &self,
        ws: &mut Workspace,
        lattice: &SampleGrid,
        hint: Option<i32>,
        seeds: &mut ColumnSeeds,
    ) -> i32 {
        let top = lattice.size().y - 1;
        self.column_bound.as_ref().map_or(top, |bound| {
            bound.first_air_row(&self.program, &self.cell_bounds, ws, lattice, hint, seeds)
        })
    }

    #[inline]
    pub fn cell_bounds_of(
        &self,
        bounds: &CellBounds,
        corners: &[Interval],
        min: IVec3,
        max: IVec3,
        terms: &mut Vec<Interval>,
    ) -> Option<Interval> {
        bounds.eval(&self.program, corners, min, max, terms)
    }

    pub fn final_density_cell_bounds(
        &self,
        corners: &[Interval],
        min: IVec3,
        max: IVec3,
        terms: &mut Vec<Interval>,
    ) -> Option<Interval> {
        self.cell_bounds
            .eval(&self.program, corners, min, max, terms)
    }

    pub fn sample_beta_climate_grids(
        &self,
        ws: &mut Workspace,
        block_x: i32,
        block_z: i32,
    ) -> ([f32; 256], [f32; 256]) {
        let volume = SampleGrid::new(
            UVec3::new(16, 1, 16),
            IVec3::new(block_x, 0, block_z),
            GridStep::ONE,
        );
        let mut values = [0.0f32; 2 * 256];
        self.fill_roots(ws, &volume, &[TEMPERATURE, VEGETATION], &mut values);
        let mut temperature = [0.0f32; 256];
        let mut vegetation = [0.0f32; 256];
        let read = |i: usize| values.get(i).copied().unwrap_or_default();
        let columns = temperature.iter_mut().zip(vegetation.iter_mut());
        for (column, (temperature, vegetation)) in (0..16i32 * 16).zip(columns) {
            let source = volume.index_unchecked(column / 16, 0, column % 16);
            *temperature = read(source);
            *vegetation = read(volume.point_count() + source);
        }
        (temperature, vegetation)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compile::tests::TEST_BLOCKS;
    use crate::router_builder::RouterBuilder;
    use mcrs_minecraft_worldgen_fixtures as corpus;

    fn dimension_router(dimension: &str, seed: u64) -> NoiseRouter {
        let settings: NoiseGeneratorSettings =
            corpus::read("noise_settings", &dimension.parse().unwrap());
        let functions = corpus::registry("density_function");
        let noises = corpus::registry("noise");
        RouterBuilder::new(&settings, &functions, &noises, seed)
            .and_then(|builder| builder.build(TEST_BLOCKS))
            .expect("the noise router builds")
            .router
    }

    fn lattice(router: &NoiseRouter, chunk_x: i32, chunk_z: i32) -> SampleGrid {
        let step = router.cell_size().unwrap();
        let cell = step.to_ivec3();
        let rows = i32::try_from(router.noise.height.get()).unwrap() / cell.y + 1;
        let columns = 16 / cell.x + 1;
        let min = IVec3::new(chunk_x * 16, router.noise.min_y, chunk_z * 16);
        SampleGrid::new(
            UVec3::new(columns as u32, rows as u32, columns as u32),
            min,
            step,
        )
    }

    fn part(full: &SampleGrid, size: IVec3, offset: IVec3) -> SampleGrid {
        let min = full.min_block() + offset * full.step_block();
        SampleGrid::new(size.as_uvec3(), min, full.step())
    }

    #[test]
    fn the_seeds_of_the_column_bound_serve_the_cell_inputs() {
        let router = dimension_router("minecraft:overworld", 845);
        let bound = router.column_bound.as_ref().unwrap();
        let mut ws = Workspace::new();
        let mut seeds = ColumnSeeds::default();
        let mut cells = CellLattice::default();
        for (chunk_x, chunk_z) in [(0, 0), (-7, 3), (35, 0)] {
            let full = lattice(&router, chunk_x, chunk_z);
            let size = full.size();
            router.final_density_first_air_row(&mut ws, &full, None, &mut seeds);
            let inner = part(
                &full,
                IVec3::new(size.x - 1, size.y / 2, size.z - 1),
                IVec3::new(1, 3, 1),
            );
            for volume in [full, inner] {
                router.cell_bounds.reset_lattice(&mut cells, &volume);
                assert!(
                    bound.fill_inputs(&router.program, &mut ws, &seeds, &mut cells),
                    "chunk ({chunk_x}, {chunk_z}) volume {volume:?} took the unseeded fill"
                );
            }
        }
    }

    #[cfg(feature = "jit")]
    #[test]
    fn the_kernels_serve_the_whole_lattice_and_each_block_cell() {
        use mcrs_minecraft_worldgen_density::FAST_PROFILE;

        if !FAST_PROFILE {
            return;
        }
        for (dimension, seed, has_block_kernel) in [
            ("minecraft:overworld", 845, true),
            ("minecraft:overworld", 1, true),
            ("minecraft:nether", 42, true),
            ("minecraft:end", 845, false),
        ] {
            let mut router = dimension_router(dimension, seed);
            router.compile_jit();
            let mut ws = Workspace::new();
            let mut jit = JitBuffers::default();
            let mut cells = CellLattice::default();
            for (chunk_x, chunk_z) in [(0, 0), (-3, 7), (-2000, 1500)] {
                let full = lattice(&router, chunk_x, chunk_z);
                let size = full.size();
                let mut seeds = ColumnSeeds::default();
                router.final_density_first_air_row(&mut ws, &full, None, &mut seeds);
                let column = part(&full, IVec3::new(1, size.y, 1), IVec3::ZERO);
                for volume in [column, full] {
                    for seeds in [&ColumnSeeds::default(), &seeds] {
                        router.cell_bounds.reset_lattice(&mut cells, &volume);
                        assert!(
                            router.fill_cell_inputs_jit(&mut ws, seeds, &mut cells, &mut jit),
                            "{dimension} seed {seed}: the cell kernel refused {volume:?}"
                        );
                    }
                }
                assert_eq!(router.block_jit.is_some(), has_block_kernel, "{dimension}");
                let Some(block) = &router.block_jit else {
                    continue;
                };
                router.pin_cell_lattice(&mut ws, &cells);
                let cell = full.step_block();
                let mut out = vec![0.0; cell.element_product() as usize];
                let blocks = size - IVec3::ONE;
                for index in 0..blocks.element_product() {
                    let at = IVec3::new(
                        index % blocks.x,
                        index / blocks.x % blocks.y,
                        index / (blocks.x * blocks.y),
                    );
                    let volume = SampleGrid::dense(cell.as_uvec3(), full.min_block() + at * cell);
                    assert!(
                        block.fill(&router.program, &mut ws, &volume, &mut out),
                        "{dimension} seed {seed}: the block kernel refused {at}"
                    );
                }
            }
        }
    }
}
