#[cfg(feature = "jit")]
use crate::block_jit::BlockJit;
use crate::cell::CellBounds;
#[cfg(feature = "jit")]
use crate::cell_geometry::CellGeometry;
#[cfg(feature = "jit")]
use crate::cell_jit::CellJit;
use crate::column_bound::ColumnBound;
use crate::column_seeds::ColumnSeeds;
use crate::density_node::{Node, NodeId};
#[cfg(feature = "jit")]
use crate::jit_kernels::JitKernels;
use crate::noise_node::SamplerId;
use crate::program::{Gather, Program, Workspace};
use crate::router_key::{RouterBuild, RouterKey};
use crate::row_count_error::RowCountError;
use glam::IVec3;
use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_noise::interval::Interval;
use mcrs_minecraft_noise::sample_grid::SampleGrid;
use mcrs_minecraft_noise::stack::{NoiseStack, Octave};
use mcrs_minecraft_worldgen_density_function::{
    CLIMATE_ROOTS, FINAL_DENSITY, NoiseGeneratorSettings, NoiseSettings, TEMPERATURE, VEGETATION,
};
#[cfg(feature = "jit")]
use std::mem;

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
    pub has_spawn_target: bool,
    pub default_block_state: VoxelId,
    pub default_fluid_state: VoxelId,
    pub water_state: VoxelId,
    pub(crate) lava_state: VoxelId,
    cell_bounds: CellBounds,
    column_bound: Option<ColumnBound>,
    build: RouterBuild,
    climate: Option<Gather>,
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
        build: RouterBuild,
        blocks: RouterBlocks,
    ) -> Self {
        let cell_bounds = CellBounds::new(&program, program.root_node(FINAL_DENSITY));
        let key = RouterKey::new(build, world_seed);
        let column_bound = cell_bounds
            .chain_input()
            .and_then(|input| ColumnBound::new(&mut program, key, input, cell_bounds.inputs()));
        let climate = program.gather(&CLIMATE_ROOTS.map(|root| program.root_node(root)));
        Self {
            program,
            sea_level: settings.sea_level,
            noise: settings.noise,
            world_seed,
            has_spawn_target: !settings.spawn_target.is_empty(),
            default_block_state: blocks.default_block,
            default_fluid_state: blocks.default_fluid,
            water_state: blocks.water,
            lava_state: blocks.lava,
            cell_bounds,
            column_bound,
            build,
            climate,
            #[cfg(feature = "jit")]
            cell_jit: None,
            #[cfg(feature = "jit")]
            block_jit: None,
        }
    }

    #[must_use]
    pub fn lava_state(&self) -> VoxelId {
        self.lava_state
    }

    #[must_use]
    pub fn key(&self) -> RouterKey {
        RouterKey::new(self.build, self.world_seed)
    }

    #[cfg(test)]
    pub(crate) fn node_count(&self) -> usize {
        self.program.len()
    }

    #[must_use]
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
        let n = volume.len();
        assert_eq!(out.len(), roots.len() * n, "one row per root");
        for (k, &root) in roots.iter().enumerate() {
            if let Some(row) = out.get_mut(k * n..(k + 1) * n) {
                self.program.fill(ws, volume, root, row);
            }
        }
    }

    pub fn fill_climate(&self, ws: &mut Workspace, volume: &SampleGrid, out: &mut [f32]) {
        match &self.climate {
            Some(gather) => self.program.fill_gathered(ws, volume, gather, out),
            None => self.fill_roots(ws, volume, &CLIMATE_ROOTS, out),
        }
    }

    pub fn fill_nodes(
        &self,
        ws: &mut Workspace,
        volume: &SampleGrid,
        nodes: &[NodeId],
        out: &mut [f32],
    ) -> Result<(), RowCountError> {
        let n = volume.len();
        if nodes.len().checked_mul(n) != Some(out.len()) {
            return Err(RowCountError {
                rows: nodes.len(),
                row: n,
                actual: out.len(),
            });
        }
        for (k, &node) in nodes.iter().enumerate() {
            if let Some(row) = out.get_mut(k * n..(k + 1) * n) {
                self.program.fill_node(ws, volume, node, row);
            }
        }
        Ok(())
    }

    pub fn fill_inputs_of(
        &self,
        bounds: &CellBounds,
        ws: &mut Workspace,
        volume: &SampleGrid,
        out: &mut Vec<f32>,
    ) {
        out.clear();
        out.resize(bounds.inputs().len() * volume.len(), 0.0);
        let filled = self.fill_nodes(ws, volume, bounds.inputs(), out);
        debug_assert!(filled.is_ok(), "the buffer holds one row per input");
    }

    pub fn fill_cell_inputs(
        &self,
        ws: &mut Workspace,
        volume: &SampleGrid,
        seeds: &ColumnSeeds,
        out: &mut [f32],
    ) -> Result<(), RowCountError> {
        #[cfg(feature = "jit")]
        if self.fill_cell_inputs_jit(ws, volume, seeds, out) {
            return Ok(());
        }
        let seeded = self
            .column_bound
            .as_ref()
            .is_some_and(|bound| bound.fill_inputs(&self.program, ws, seeds, volume, out));
        if seeded {
            return Ok(());
        }
        self.fill_nodes(ws, volume, self.cell_inputs(), out)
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
        self.cell_jit = CellJit::compile(&mut self.program, self.cell_bounds.inputs(), geometry);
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
        volume: &SampleGrid,
        seeds: &ColumnSeeds,
        out: &mut [f32],
    ) -> bool {
        let Some(cell) = &self.cell_jit else {
            return false;
        };
        let seed = |node: NodeId, plane: &SampleGrid, row: &mut [f32]| {
            self.column_bound
                .as_ref()?
                .copy_row(seeds, node, plane, row)
        };
        let mut jit = mem::take(ws.jit_scratch());
        let filled = cell.fill(&self.program, ws, &mut jit, volume, seed, out);
        *ws.jit_scratch() = jit;
        filled
    }

    pub fn pin_cell_lattice(&self, ws: &mut Workspace, volume: &SampleGrid, values: &[f32]) {
        self.pin_lattice_of(&self.cell_bounds, ws, volume, values);
    }

    pub fn pin_lattice_of(
        &self,
        bounds: &CellBounds,
        ws: &mut Workspace,
        volume: &SampleGrid,
        values: &[f32],
    ) {
        let stride = volume.len();
        assert_eq!(
            values.len(),
            bounds.wrappers().len() * stride,
            "one row per interpolated wrapper"
        );
        for (k, &wrapper) in bounds.wrappers().iter().enumerate() {
            let (Node::Interpolated { cell, .. }, Some(row)) = (
                self.program.node(wrapper),
                values.get(k * stride..(k + 1) * stride),
            ) else {
                continue;
            };
            ws.pin_lattice(*cell, volume, row);
        }
    }

    #[inline]
    pub fn cell_inputs(&self) -> &[NodeId] {
        self.cell_bounds.inputs()
    }

    #[inline]
    pub fn cell_size(&self) -> Option<IVec3> {
        self.cell_bounds.cell_size()
    }

    pub fn final_density_chain_bound(
        &self,
        values: &[f32],
        lattice: &SampleGrid,
        at: IVec3,
        min: IVec3,
        max: IVec3,
    ) -> Option<Interval> {
        self.cell_bounds
            .chain_bound(&self.program, values, lattice, at, min, max)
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
            IVec3::new(16, 1, 16),
            IVec3::new(block_x, 0, block_z),
            IVec3::ONE,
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
            *vegetation = read(volume.len() + source);
        }
        (temperature, vegetation)
    }

    pub fn sample_beta_climate(
        &self,
        ws: &mut Workspace,
        block_x: i32,
        block_z: i32,
    ) -> (f32, f32) {
        let volume = SampleGrid::point(IVec3::new(block_x, 0, block_z));
        let mut values = [0.0f32; 2];
        self.fill_roots(ws, &volume, &[TEMPERATURE, VEGETATION], &mut values);
        (values[0], values[1])
    }
}
