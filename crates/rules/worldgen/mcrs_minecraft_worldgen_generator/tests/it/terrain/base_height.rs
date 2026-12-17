use crate::bare_fill::fill_bare;
use mcrs_minecraft_volume::ColumnLayout;
use mcrs_minecraft_worldgen_aquifer::aquifer_cells::AquiferCells;
use mcrs_minecraft_worldgen_density::program::Workspace;
use mcrs_minecraft_worldgen_seed_map::HeightProbe;
use mcrs_voxel::ColumnPos;

use mcrs_minecraft_heightmap::{HeightmapKinds, heightmap_predicates};
use mcrs_minecraft_worldgen_seed_map::base_height;
use mcrs_minecraft_worldgen_staging::ColumnBlocks;
use mcrs_minecraft_worldgen_terrain::build_terrain_heightmaps;

use mcrs_minecraft_registry_fixtures::block_tags;
use mcrs_minecraft_registry_fixtures::blocks;
use mcrs_minecraft_worldgen_corpus_fixtures::support::build_settings_router;

const MIN_Y: i32 = -64;
const HEIGHT: i32 = 384;
const COLUMNS: [(i32, i32); 6] = [(0, 0), (15, 15), (7, 8), (3, 12), (15, 0), (0, 15)];

#[test]
fn base_height_matches_a_descent_of_the_raw_fill() {
    let terrain = build_settings_router("overworld", 42).unwrap();
    let predicates = heightmap_predicates(blocks(), block_tags().unwrap());
    let layout = ColumnLayout::new(-4, 24).expect("a column extent");
    let mut column = ColumnBlocks::new(layout);
    let mut probe = HeightProbe::default();
    for (chunk_x, chunk_z) in [(3, -7), (-12, 5), (0, 0), (40, 0)] {
        let mut cells = AquiferCells::default();
        fill_bare(
            &mut column,
            ColumnPos::new(chunk_x, chunk_z),
            layout,
            &terrain,
            &mut cells,
            None,
            &mut Workspace::new(),
        )
        .expect("a bare column has no biomes to sample");
        let maps = build_terrain_heightmaps(&column, &predicates).expect("a dense column");
        for (lx, lz) in COLUMNS {
            let (x, z) = (chunk_x * 16 + lx, chunk_z * 16 + lz);
            let surface = base_height(
                &terrain,
                &mut probe,
                |state| predicates.get(state).contains(HeightmapKinds::SURFACE),
                x,
                z,
                MIN_Y,
                HEIGHT,
            );
            let solid = base_height(
                &terrain,
                &mut probe,
                |state| predicates.get(state).contains(HeightmapKinds::SOLID),
                x,
                z,
                MIN_Y,
                HEIGHT,
            );
            assert_eq!(
                surface,
                maps.surface.get(lx as usize, lz as usize),
                "WORLD_SURFACE_WG at ({x}, {z})"
            );
            assert_eq!(
                solid,
                maps.solid.get(lx as usize, lz as usize),
                "OCEAN_FLOOR_WG at ({x}, {z})"
            );
            if (x, z) == (40 * 16 + 7, 8) {
                assert_eq!(surface, terrain.router.sea_level);
                assert!(
                    solid < surface,
                    "floor {solid} under the water surface {surface}"
                );
                assert!(solid > MIN_Y, "the floor is a real block, not the fallback");
            }
        }
    }

    let above_the_noise = base_height(
        &terrain,
        &mut probe,
        |state| predicates.get(state).contains(HeightmapKinds::SURFACE),
        0,
        0,
        400,
        16,
    );
    assert_eq!(above_the_noise, 400);
}
