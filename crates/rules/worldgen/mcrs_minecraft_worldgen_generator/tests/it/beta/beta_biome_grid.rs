use glam::IVec3;
use mcrs_minecraft_biome::source::{BiomeSource, beta_biome_from_climate};
use mcrs_minecraft_noise::sample_grid::SampleGrid;
use mcrs_minecraft_worldgen_density::program::Workspace;
use mcrs_minecraft_worldgen_density_function::{TEMPERATURE, VEGETATION};
use mcrs_minecraft_worldgen_generator_fixtures::biome_grid::BiomeGrid;
use mcrs_minecraft_worldgen_seed_map::BiomeBuffers;

use mcrs_minecraft_worldgen_corpus_fixtures::beta_surface::build_beta_biome_source;
use mcrs_minecraft_worldgen_corpus_fixtures::support::build_beta_router;
use mcrs_minecraft_worldgen_seed_map::{ColumnBiomes, beta_biome_grid};

#[test]
fn every_cell_is_the_biome_its_climate_answers_and_a_ring_cell_is_the_neighbour_s() {
    let router = build_beta_router().unwrap().router;
    let (source, _) = build_beta_biome_source().unwrap();
    let ColumnBiomes::Beta(beta) =
        mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::column_biomes(&source)
    else {
        panic!("a Beta source narrows to Beta biomes");
    };
    let mut ws = Workspace::new();
    let BiomeSource::Beta {
        land_biomes,
        lookup,
    } = &source
    else {
        panic!("the helper builds a Beta source");
    };

    for (chunk_x, chunk_z) in [(0, 0), (3, -2)] {
        let grid = BiomeGrid::from_window(beta_biome_grid(
            &router,
            &beta,
            chunk_x * 16,
            chunk_z * 16,
            &mut BiomeBuffers::default(),
        ));
        for gx in 0..6 {
            for gz in 0..6 {
                let at = IVec3::new(grid.volume.block_x(gx), 0, grid.volume.block_z(gz));
                let mut climate = [0.0f32; 2];
                router.fill_roots(
                    &mut ws,
                    &SampleGrid::point(at),
                    &[TEMPERATURE, VEGETATION],
                    &mut climate,
                );
                let [temperature, humidity] = climate;
                let expected = land_biomes
                    [beta_biome_from_climate(lookup, temperature, humidity) as usize]
                    .narrow()
                    .expect("the biome is an id the grid can store");
                assert_eq!(
                    grid.get(gx, 0, gz),
                    expected,
                    "cell {gx},{gz} of column {chunk_x},{chunk_z}"
                );
            }
        }
    }

    let (chunk_x, chunk_z) = (-11, 6);

    let column = BiomeGrid::from_window(beta_biome_grid(
        &router,
        &beta,
        chunk_x * 16,
        chunk_z * 16,
        &mut BiomeBuffers::default(),
    ));
    let west = BiomeGrid::from_window(beta_biome_grid(
        &router,
        &beta,
        (chunk_x - 1) * 16,
        chunk_z * 16,
        &mut BiomeBuffers::default(),
    ));
    let north = BiomeGrid::from_window(beta_biome_grid(
        &router,
        &beta,
        chunk_x * 16,
        (chunk_z - 1) * 16,
        &mut BiomeBuffers::default(),
    ));

    for gz in 1..5 {
        assert_eq!(
            column.get(0, 0, gz),
            west.get(4, 0, gz),
            "west ring, row {gz}"
        );
    }
    for gx in 1..5 {
        assert_eq!(
            column.get(gx, 0, 0),
            north.get(gx, 0, 4),
            "north ring, column {gx}"
        );
    }
}
