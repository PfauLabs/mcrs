use glam::{IVec3, UVec3};
use mcrs_minecraft_noise::interval::Interval;
use mcrs_minecraft_noise::sample_grid::SampleGrid;
use mcrs_minecraft_worldgen::beard::{Beard, BeardBuffers};
use mcrs_minecraft_worldgen_aquifer::aquifer::FluidField;
use mcrs_minecraft_worldgen_aquifer::fluid_status::FluidStatus;
use mcrs_minecraft_worldgen_density::program::Workspace;
use mcrs_minecraft_worldgen_density_router::{
    CELL_BOUNDS_SLACK, CellLattice, ColumnSeeds, JitBuffers, NoiseRouter,
};
use mcrs_voxel::ColumnPos;
use std::collections::HashMap;

struct PlaneColumn {
    rows: usize,
    values: Vec<f32>,
}

pub(crate) struct LatticePlanes {
    current: HashMap<i64, PlaneColumn>,
    previous: HashMap<i64, PlaneColumn>,
    spare: Vec<PlaneColumn>,
    capacity: usize,
}

pub(crate) const KEPT_COLUMNS: usize = 2048;

impl LatticePlanes {
    pub(crate) fn with_capacity(columns: usize) -> Self {
        Self {
            current: HashMap::new(),
            previous: HashMap::new(),
            spare: Vec::new(),
            capacity: columns,
        }
    }

    pub(crate) fn clear(&mut self) {
        self.spare
            .extend(self.current.drain().map(|(_, plane)| plane));
        self.spare
            .extend(self.previous.drain().map(|(_, plane)| plane));
    }

    fn get(&self, key: i64) -> Option<&PlaneColumn> {
        self.current.get(&key).or_else(|| self.previous.get(&key))
    }

    fn put(&mut self, key: i64, rows: usize, column: &[f32]) {
        if self.current.len() >= self.capacity {
            std::mem::swap(&mut self.current, &mut self.previous);
            self.spare
                .extend(self.current.drain().map(|(_, plane)| plane));
        }
        let mut values = self.spare.pop().map_or_else(Vec::new, |plane| plane.values);
        values.clear();
        values.extend_from_slice(column);
        if let Some(replaced) = self.current.insert(key, PlaneColumn { rows, values }) {
            self.spare.push(replaced);
        }
    }

    pub(crate) fn holds_corner(&self, col: ColumnPos) -> bool {
        let (Some(x), Some(z)) = (col.x.checked_mul(16), col.z.checked_mul(16)) else {
            return false;
        };
        self.get(plane_key(x, z)).is_some()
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
pub(crate) enum CellFill {
    Solid,
    Uniform(FluidStatus),
    Mixed,
}

pub(crate) fn chunk_cells(
    noise_router: &NoiseRouter,
    block_x: i32,
    block_z: i32,
) -> Option<SampleGrid> {
    let step = noise_router.cell_size()?;
    let cell = step.to_ivec3();
    if 16 % cell.x != 0 || 16 % cell.y != 0 || 16 % cell.z != 0 {
        return None;
    }
    let height = noise_router.noise.height.get() as i32;
    if noise_router.noise.min_y % 16 != 0 || height % 16 != 0 {
        return None;
    }
    Some(SampleGrid::new(
        UVec3::new(
            (16 / cell.x) as u32,
            (height / cell.y) as u32,
            (16 / cell.z) as u32,
        ),
        IVec3::new(block_x, noise_router.noise.min_y, block_z),
        step,
    ))
}

pub(crate) fn cell_nodes(cells: &SampleGrid, rows: i32) -> SampleGrid {
    SampleGrid::new(
        UVec3::new(
            (cells.size().x + 1) as u32,
            rows as u32,
            (cells.size().z + 1) as u32,
        ),
        cells.min_block(),
        cells.step(),
    )
}

impl DensityBuffers {
    pub(crate) fn fill_lattice(
        &mut self,
        noise_router: &NoiseRouter,
        cells: &SampleGrid,
        beard: Option<&Beard>,
        planes: &mut LatticePlanes,
    ) {
        let size = cells.size();
        let full = cell_nodes(cells, size.y + 1);
        let hint = borrowed_columns(&full)
            .filter_map(|(x, z)| planes.get(plane_key(full.block_x(x), full.block_z(z))))
            .map(|column| column.rows)
            .max()
            .map(|held| held as i32 - 1);
        let first_air =
            noise_router.final_density_first_air_row(&mut self.ws, &full, hint, &mut self.columns);
        let bearded = beard.and_then(|beard| {
            (first_air..size.y).rev().find(|&cell_y| {
                (0..size.z).any(|cell_z| {
                    (0..size.x).any(|cell_x| {
                        let world = IVec3::new(
                            cells.block_x(cell_x),
                            cells.block_y(cell_y),
                            cells.block_z(cell_z),
                        );
                        beard.intersects(&SampleGrid::dense(cells.step_block().as_uvec3(), world))
                    })
                })
            })
        });
        let rows = bearded.map_or(first_air, |cell_y| cell_y + 1) + 1;
        self.compute_lattice(
            noise_router,
            cell_nodes(cells, rows.min(size.y + 1)),
            planes,
        );
    }

    pub(crate) fn holds_row(&self, cell_y: i32) -> bool {
        self.lattice.holds_cell_row(cell_y)
    }

    pub(crate) fn extend_lattice(
        &mut self,
        noise_router: &NoiseRouter,
        cells: &SampleGrid,
        planes: &mut LatticePlanes,
    ) {
        self.compute_lattice(noise_router, cell_nodes(cells, cells.size().y + 1), planes);
    }

    fn compute_lattice(
        &mut self,
        noise_router: &NoiseRouter,
        volume: SampleGrid,
        planes: &mut LatticePlanes,
    ) {
        let Self {
            ws,
            columns,
            block,
            jit,
            lattice: inputs,
            x_edge,
            z_edge,
            edge_values,
            ..
        } = self;
        let (nx, nz) = (volume.size().x, volume.size().z);

        x_edge.clear();
        x_edge.extend(x_edge_columns(&volume));
        z_edge.clear();
        z_edge.extend(z_edge_columns(&volume));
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
                jit,
                IVec3::new(1, 0, 1),
                IVec3::new(nx - 1, size_y, nz - 1),
                inputs,
            )?;
            let held = held_x.map_or(0, |held| held as i32);
            if held < size_y {
                lattice.fill(
                    ws,
                    block,
                    jit,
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
                    jit,
                    IVec3::new(1, held, 0),
                    IVec3::new(nx - 1, size_y - held, 1),
                    inputs,
                )?;
            }
            Some(())
        });
        if filled.flatten().is_none() {
            noise_router.fill_cell_inputs(ws, &volume, columns, inputs, jit);
        }

        for (x, z) in (0..nz)
            .map(|z| (nx - 1, z))
            .chain((0..nx - 1).map(|x| (x, nz - 1)))
        {
            if let Some(rows) = inputs.copy_column(x, z, edge_values) {
                planes.put(
                    plane_key(volume.block_x(x), volume.block_z(z)),
                    rows,
                    edge_values,
                );
            }
        }

        noise_router.pin_cell_lattice(ws, inputs);
    }

    pub(crate) fn classify_cell(
        &mut self,
        noise_router: &NoiseRouter,
        at: IVec3,
        cell: &SampleGrid,
        fluid: &mut FluidField<'_>,
    ) -> CellFill {
        if !self.holds_row(at.y) {
            return settle(cell, fluid);
        }
        let (min, max) = (cell.min_block(), cell.max_block());
        let air = noise_router
            .final_density_chain_bound(&self.lattice, at, min, max)
            .filter(|chain| chain.max() < -CELL_BOUNDS_SLACK);
        if let Some(chain) = air {
            return verdict(chain, cell, fluid);
        }
        self.lattice.corner_bounds(at, &mut self.corners);
        let Some(bounds) =
            noise_router.final_density_cell_bounds(&self.corners, min, max, &mut self.cell_terms)
        else {
            return CellFill::Mixed;
        };
        match verdict(bounds, cell, fluid) {
            CellFill::Mixed => {}
            settled => return settled,
        }

        self.lattice
            .sampled_bounds(at, cell.size(), &mut self.corners);
        let Some(bounds) =
            noise_router.final_density_cell_bounds(&self.corners, min, max, &mut self.cell_terms)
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

fn x_edge_columns(volume: &SampleGrid) -> impl Iterator<Item = (i32, i32)> {
    (0..volume.size().z).map(|z| (0, z))
}

fn z_edge_columns(volume: &SampleGrid) -> impl Iterator<Item = (i32, i32)> {
    (1..volume.size().x).map(|x| (x, 0))
}

fn borrowed_columns(volume: &SampleGrid) -> impl Iterator<Item = (i32, i32)> {
    x_edge_columns(volume).chain(z_edge_columns(volume))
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
        jit: &mut JitBuffers,
        origin: IVec3,
        size: IVec3,
        target: &mut CellLattice,
    ) -> Option<()> {
        let volume = &self.volume;
        let part = SampleGrid::new(
            size.as_uvec3(),
            IVec3::new(
                volume.block_x(origin.x),
                volume.block_y(origin.y),
                volume.block_z(origin.z),
            ),
            volume.step(),
        );
        self.noise_router
            .fill_cell_inputs(ws, &part, self.columns, block, jit);
        target.copy_block(block, origin)
    }
}

#[derive(Default)]
pub struct DensityBuffers {
    pub(crate) ws: Workspace,
    pub(crate) density: Vec<f32>,
    pub(crate) barrier: Vec<f32>,
    pub(crate) corners: Vec<Interval>,
    pub(crate) cell_terms: Vec<Interval>,
    pub(crate) columns: ColumnSeeds,
    pub(crate) block: CellLattice,
    pub(crate) jit: JitBuffers,
    pub(crate) beard_buffers: BeardBuffers,
    pub(crate) lattice: CellLattice,
    pub(crate) x_edge: Vec<(i32, i32)>,
    pub(crate) z_edge: Vec<(i32, i32)>,
    pub(crate) edge_values: Vec<f32>,
}

#[cfg(test)]
mod tests {
    use mcrs_minecraft_noise::interval::Interval;
    use mcrs_minecraft_noise::sample_grid::SampleGrid;
    use mcrs_minecraft_worldgen_aquifer::aquifer_cells::AquiferCells;
    use mcrs_minecraft_worldgen_aquifer::aquifer_memory::AquiferMemory;
    use mcrs_minecraft_worldgen_density::program::Workspace;
    use mcrs_minecraft_worldgen_density_router::{CellLattice, ColumnSeeds};

    use crate::chunk_lattice::{
        CellFill, DensityBuffers, KEPT_COLUMNS, LatticePlanes, cell_nodes, chunk_cells,
    };
    use crate::column_fill::column_fluid_field;

    use mcrs_minecraft_worldgen_corpus_fixtures::support::build_settings_router;

    #[test]
    fn a_lattice_node_does_not_depend_on_the_volume_around_it() {
        use glam::{IVec3, UVec3};

        let router = build_settings_router("overworld", 777).unwrap().router;
        let step = router.cell_size().expect("the router has a cell lattice");
        let cell = step.to_ivec3();
        let mut fill = DensityBuffers::default();
        let mut planes = LatticePlanes::with_capacity(KEPT_COLUMNS);
        let min_y = router.noise.min_y;
        let rows = router.noise.height.get() as i32 / cell.y + 1;

        let cells = chunk_cells(&router, 0, 0).expect("the router has a cell lattice");
        fill.fill_lattice(&router, &cells, None, &mut planes);
        fill.extend_lattice(&router, &cells, &mut planes);
        let ws = &mut fill.ws;
        let part = SampleGrid::new(
            UVec3::new(4, rows as u32, 4),
            IVec3::new(cell.x, min_y, cell.z),
            step,
        );
        let mut alone = CellLattice::default();
        router.fill_cell_inputs(
            ws,
            &part,
            &ColumnSeeds::default(),
            &mut alone,
            &mut fill.jit,
        );

        let rows = rows as usize;
        let (mut here, mut there) = (Vec::new(), Vec::new());
        let mut compared = 0;
        for x in 0..4 {
            for z in 0..4 {
                alone
                    .copy_column(x, z, &mut here)
                    .expect("the lattice holds the column");
                fill.lattice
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

    fn lattice_values(lattice: &DensityBuffers, cells: &SampleGrid) -> Vec<f32> {
        let size = cells.size();
        let (mut all, mut column) = (Vec::new(), Vec::new());
        for z in 0..=size.z {
            for x in 0..=size.x {
                lattice
                    .lattice
                    .copy_column(x, z, &mut column)
                    .expect("the lattice holds the column");
                all.extend_from_slice(&column);
            }
        }
        all
    }

    #[test]
    fn a_lattice_borrowing_shorter_neighbour_planes_matches_a_lattice_filled_alone() {
        let router = build_settings_router("overworld", 845).unwrap().router;
        let mut planes = LatticePlanes::with_capacity(KEPT_COLUMNS);

        let cells = |x, z| chunk_cells(&router, x, z).expect("the router has a cell lattice");
        let west_cells = cells(0, 0);
        let mut west = DensityBuffers::default();
        west.fill_lattice(&router, &west_cells, None, &mut planes);
        west.compute_lattice(&router, cell_nodes(&west_cells, 3), &mut planes);
        let north_cells = cells(16, -16);
        let mut north = DensityBuffers::default();
        north.fill_lattice(&router, &north_cells, None, &mut planes);
        north.extend_lattice(&router, &north_cells, &mut planes);

        let here = cells(16, 0);
        let mut borrowing = DensityBuffers::default();
        borrowing.fill_lattice(&router, &here, None, &mut planes);
        borrowing.extend_lattice(&router, &here, &mut planes);

        planes = LatticePlanes::with_capacity(KEPT_COLUMNS);
        let mut alone = DensityBuffers::default();
        alone.fill_lattice(&router, &here, None, &mut planes);
        alone.extend_lattice(&router, &here, &mut planes);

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

            const SIDE: i32 = 8;

            let terrain = build_settings_router("overworld", 845).unwrap();
            let router = &terrain.router;
            let step = router.cell_size().expect("the router has a cell lattice");
            let cell = step.to_ivec3();
            let mut fill = DensityBuffers::default();
            let mut planes = LatticePlanes::with_capacity(KEPT_COLUMNS);
            let mut memory = AquiferMemory::default();
            let mut fluid_ws = Workspace::new();
            let mut dense = vec![0.0f32; (cell.x * cell.y * cell.z) as usize];
            let (mut cells, mut settled) = (0u64, 0u64);

            let chunks = [("ocean", (0, 0)), ("inland", (40, 40))]
                .into_iter()
                .flat_map(|(label, origin)| {
                    (0..SIDE * SIDE).map(move |i| (label, origin.0 + i % SIDE, origin.1 + i / SIDE))
                });
            for (label, cx, cz) in chunks {
                let chunk =
                    chunk_cells(router, cx * 16, cz * 16).expect("the router has a cell lattice");
                fill.fill_lattice(router, &chunk, None, &mut planes);
                fill.extend_lattice(router, &chunk, &mut planes);
                let mut aquifer = AquiferCells::default();
                let mut fluid = column_fluid_field(
                    &terrain,
                    &mut aquifer,
                    &mut fluid_ws,
                    cx * 16,
                    cz * 16,
                    &mut memory,
                );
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
                    let volume = SampleGrid::dense(cell.as_uvec3(), min);
                    let verdict = fill.classify_cell(router, at, &volume, &mut fluid);
                    fill.lattice.corner_bounds(at, &mut fill.corners);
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
            println!("checked {cells} cells, {settled} of them settled");
            assert!(settled > 0, "no cell settled, so the bound went untested");
        }
    }
}
