use crate::lattice_values::lattice_values;
use crate::vanilla_parity::dimension_router;
use glam::IVec3;
use mcrs_minecraft_noise::sample_grid::GridStep;
use mcrs_minecraft_noise::sample_grid::SampleGrid;
use mcrs_minecraft_resource::rl;
use mcrs_minecraft_worldgen_density::FAST_PROFILE;
use mcrs_minecraft_worldgen_density::program::Workspace;
use mcrs_minecraft_worldgen_density_function::FINAL_DENSITY;
use mcrs_minecraft_worldgen_density_router::{
    CellLattice, ColumnSeeds, JitBuffers, NoiseRouter, RouterBuild,
};

fn routers(dimension: &str, seed: u64) -> (NoiseRouter, NoiseRouter, [bool; 2]) {
    let settings = match dimension {
        "nether" => rl!("minecraft:nether").to_buf(),
        "end" => rl!("minecraft:end").to_buf(),
        _ => rl!("minecraft:overworld").to_buf(),
    };
    let plain = dimension_router(&settings, seed, RouterBuild::new(0));
    let mut jitted = dimension_router(&settings, seed, RouterBuild::new(1));
    let kernels = jitted.compile_jit();
    (plain, jitted, [kernels.cell_inputs, kernels.final_density])
}

fn lattice(router: &NoiseRouter, chunk_x: i32, chunk_z: i32) -> SampleGrid {
    let step = router.cell_size().unwrap();
    let cell = step.to_ivec3();
    let rows = i32::try_from(router.noise.height.get()).unwrap() / cell.y + 1;
    let columns = 16 / cell.x + 1;
    let min = IVec3::new(chunk_x * 16, router.noise.min_y, chunk_z * 16);
    SampleGrid::new(IVec3::new(columns, rows, columns), min, step)
}

fn differing(want: &[f32], got: &[f32]) -> usize {
    want.iter()
        .zip(got)
        .filter(|(a, b)| a.to_bits() != b.to_bits())
        .count()
}

#[test]
fn jit_cell_inputs_match_the_interpreter_bit_for_bit() {
    let cases = [
        ("overworld", 845, [true, true]),
        ("overworld", 42, [true, true]),
        ("nether", 845, [true, true]),
        ("end", 845, [true, false]),
    ];
    for (dimension, seed, expected) in cases {
        let (plain, jitted, kernels) = routers(dimension, seed);
        assert_eq!(
            kernels,
            expected.map(|compiles| compiles && FAST_PROFILE),
            "{dimension}: the kernels that compile"
        );
        let mut ws = Workspace::new();
        let mut jit = JitBuffers::default();
        let (mut want_cells, mut got_cells) = (CellLattice::default(), CellLattice::default());
        let (mut diffs, mut total) = (0, 0);
        for (chunk_x, chunk_z) in [(0, 0), (-3, 7), (125, -94), (-2000, 1500)] {
            let full = lattice(&plain, chunk_x, chunk_z);
            let size = full.size();
            let cell = full.step_block();
            let mut seeded = ColumnSeeds::default();
            plain.final_density_first_air_row(&mut ws, &full, None, &mut seeded);
            let mut jit_seeded = ColumnSeeds::default();
            jitted.final_density_first_air_row(&mut ws, &full, None, &mut jit_seeded);
            let parts = [
                (size, IVec3::ZERO, true),
                (
                    size - IVec3::new(1, size.y / 2, 1),
                    IVec3::new(1, 0, 1),
                    false,
                ),
                (
                    IVec3::new(1, size.y / 3, size.z),
                    IVec3::new(0, size.y / 2, 0),
                    false,
                ),
                (
                    IVec3::new(size.x, 1, size.z),
                    IVec3::new(0, size.y - 1, 0),
                    false,
                ),
                (IVec3::new(1, size.y, 1), IVec3::ZERO, true),
            ];
            for (part, offset, served) in parts {
                let volume = SampleGrid::new(
                    part,
                    full.min_block() + offset * cell,
                    GridStep::of(cell).unwrap(),
                );
                plain.fill_cell_inputs(
                    &mut ws,
                    &volume,
                    &ColumnSeeds::default(),
                    &mut want_cells,
                    &mut jit,
                );
                let interpreted = ws.take_count().evaluated;
                let want = lattice_values(&want_cells, &volume);
                for scratch in [&ColumnSeeds::default(), &jit_seeded] {
                    jitted.fill_cell_inputs(&mut ws, &volume, scratch, &mut got_cells, &mut jit);
                    let evaluated = ws.take_count().evaluated;
                    assert!(
                        !(served && FAST_PROFILE) || evaluated < interpreted,
                        "{dimension}: the kernel serves {part}, the interpreter evaluated {evaluated} of {interpreted}"
                    );
                    let got = lattice_values(&got_cells, &volume);
                    diffs += differing(&want, &got);
                    total += want.len();
                }
            }
        }
        assert_eq!(
            diffs, 0,
            "{dimension} seed {seed}: {diffs} of {total} values differ"
        );
    }
}

#[test]
fn jit_final_density_matches_the_interpreter_bit_for_bit() {
    for (dimension, seed) in [("overworld", 845), ("overworld", 1), ("nether", 42)] {
        let (plain, jitted, kernels) = routers(dimension, seed);
        assert_eq!(
            kernels, [FAST_PROFILE; 2],
            "{dimension}: the kernels that compile"
        );
        let (mut diffs, mut total) = (0, 0);
        for (chunk_x, chunk_z) in [(0, 0), (-3, 7), (-2000, 1500)] {
            let lattice = lattice(&plain, chunk_x, chunk_z);
            let cell = lattice.step_block();
            let mut cells = CellLattice::default();
            let mut pinned = Workspace::new();
            let mut jit = JitBuffers::default();
            let scratch = ColumnSeeds::default();
            plain.fill_cell_inputs(&mut pinned, &lattice, &scratch, &mut cells, &mut jit);
            plain.pin_cell_lattice(&mut pinned, &cells);
            pinned.take_count();
            let mut fresh = Workspace::new();
            let cells = lattice.size() - IVec3::ONE;
            for index in 0..cells.x * cells.y * cells.z {
                let at = IVec3::new(
                    index % cells.x,
                    index / cells.x % cells.y,
                    index / (cells.x * cells.y),
                );
                let volume = SampleGrid::dense(cell, lattice.min_block() + at * cell);
                let mut want = vec![0.0f32; volume.len()];
                plain.fill_roots(&mut pinned, &volume, &[FINAL_DENSITY], &mut want);
                let interpreted = pinned.take_count().evaluated;
                let mut got = vec![f32::NAN; volume.len()];
                jitted.fill_final_density(&mut pinned, &volume, &mut got);
                assert!(
                    !FAST_PROFILE || pinned.take_count().evaluated < interpreted,
                    "{dimension}: the kernel serves {at}"
                );
                diffs += differing(&want, &got);
                jitted.fill_final_density(&mut fresh, &volume, &mut got);
                diffs += differing(&want, &got);
                total += 2 * want.len();
            }
        }
        assert_eq!(
            diffs, 0,
            "{dimension} seed {seed}: {diffs} of {total} block densities differ"
        );
    }
}
