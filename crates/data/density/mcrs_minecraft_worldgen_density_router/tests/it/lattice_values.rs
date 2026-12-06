use mcrs_minecraft_noise::sample_grid::SampleGrid;
use mcrs_minecraft_worldgen_density_router::CellLattice;

pub fn lattice_values(lattice: &CellLattice, volume: &SampleGrid) -> Vec<f32> {
    let size = volume.size();
    let (mut all, mut column) = (Vec::new(), Vec::new());
    for z in 0..size.z {
        for x in 0..size.x {
            lattice
                .copy_column(x, z, &mut column)
                .expect("the lattice holds the volume");
            all.extend_from_slice(&column);
        }
    }
    all
}
