use glam::{IVec3, UVec3};
use mcrs_minecraft_noise::sample_grid::SampleGrid;
use mcrs_minecraft_worldgen_density::program::Workspace;
use mcrs_minecraft_worldgen_density_router::{
    CellLattice, ColumnSeeds, JitBuffers, NoiseRouter, RouterKey,
};
use std::collections::HashMap;
use std::collections::hash_map::Entry;

#[derive(Default)]
pub(crate) struct ProbeLattice {
    owner: Option<RouterKey>,
    columns: HashMap<(i32, i32), Box<[f32]>>,
    lattice: CellLattice,
    node: CellLattice,
    jit: JitBuffers,
    sampled: Vec<f32>,
}

impl ProbeLattice {
    pub(crate) fn clear(&mut self) {
        self.columns.clear();
    }

    pub(crate) fn pin(&mut self, router: &NoiseRouter, ws: &mut Workspace, x: i32, z: i32) {
        let Some(step) = router.cell_size() else {
            return;
        };
        let cell = step.to_ivec3();
        let (min_y, height) = (router.noise.min_y, router.noise.height.get() as i32);
        if min_y % cell.y != 0 || height % cell.y != 0 {
            return;
        }
        let rows = height / cell.y + 1;
        let base = IVec3::new(
            step.x.floor_div(x) * cell.x,
            min_y,
            step.z.floor_div(z) * cell.z,
        );
        let lattice = SampleGrid::new(UVec3::new(2, rows as u32, 2), base, step);
        router.reset_cell_lattice(&mut self.lattice, &lattice);
        if self.lattice.is_empty() {
            return;
        }
        let owner = router.key();
        if self.owner != Some(owner) {
            self.owner = Some(owner);
            self.columns.clear();
        }
        for node_z in 0..2 {
            for node_x in 0..2 {
                let at = IVec3::new(base.x + node_x * cell.x, min_y, base.z + node_z * cell.z);
                let column = match self.columns.entry((at.x, at.z)) {
                    Entry::Occupied(entry) => entry.into_mut(),
                    Entry::Vacant(entry) => {
                        let nodes = SampleGrid::new(UVec3::new(1, rows as u32, 1), at, step);
                        router.fill_cell_inputs(
                            ws,
                            &nodes,
                            &ColumnSeeds::default(),
                            &mut self.node,
                            &mut self.jit,
                        );
                        if self.node.copy_column(0, 0, &mut self.sampled).is_none() {
                            return;
                        }
                        entry.insert(self.sampled.as_slice().into())
                    }
                };
                if self
                    .lattice
                    .lend(node_x, node_z, column, rows as usize, rows as usize)
                    .is_none()
                {
                    return;
                }
            }
        }
        router.pin_cell_lattice(ws, &self.lattice);
    }
}
