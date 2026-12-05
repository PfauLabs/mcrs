use mcrs_minecraft_noise::interval::Interval;
use mcrs_minecraft_noise::sample_grid::SampleGrid;
use mcrs_minecraft_worldgen_aquifer::aquifer_cells::AquiferCells;
use mcrs_minecraft_worldgen_aquifer::aquifer_memory::AquiferMemory;
use mcrs_minecraft_worldgen_density_router::{CellLattice, ColumnSeeds};

use crate::{
    CellFill, ChunkLattice, FillBuffers, LatticePlanes, cell_nodes, chunk_cells, column_fluid_field,
};

use crate::tests::build_settings_router;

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
                let chunk =
                    chunk_cells(router, cx * 16, cz * 16).expect("the router has a cell lattice");
                let mut lattice = ChunkLattice::fill(router, &chunk, None, &mut fill, &mut planes);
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
