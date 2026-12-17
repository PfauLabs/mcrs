use mcrs_minecraft_engine_section::non_air_block_count;
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_volume::ColumnLayout;
use mcrs_minecraft_worldgen_density_router::RouterBuild;
use mcrs_minecraft_worldgen_seed_map::ColumnBiomes;
use mcrs_minecraft_worldgen_staging::ColumnBlocks;
use mcrs_minecraft_worldgen_terrain::FillWorker;

use mcrs_minecraft_worldgen_builtin as builtin;
use mcrs_minecraft_worldgen_density_function::DensityFunctionHolder;
use mcrs_minecraft_worldgen_density_function::NoiseGeneratorSettings;
use mcrs_minecraft_worldgen_density_router::RouterBuilder;
use mcrs_minecraft_worldgen_terrain::generate_column;
use std::collections::BTreeMap;

fn load_noise_settings(name: &str) -> NoiseGeneratorSettings {
    builtin::noise_settings()
        .remove(&ResourceLocationBuf::minecraft(name).unwrap())
        .unwrap_or_else(|| panic!("noise_settings/{name} must be built in"))
}

fn load_beta_density_functions() -> BTreeMap<ResourceLocationBuf, DensityFunctionHolder> {
    builtin::density_functions()
        .unwrap()
        .into_iter()
        .filter(|(id, _)| id.path().starts_with("beta/"))
        .collect()
}

#[test]
fn beta_sections_outside_noise_range_are_air() {
    let settings = load_noise_settings("beta");
    assert_eq!(settings.noise.min_y, 0, "beta min_y must be 0");
    assert_eq!(settings.noise.height.get(), 128, "beta height must be 128");

    let functions = load_beta_density_functions();
    let noises = BTreeMap::new();
    let terrain = RouterBuilder::new(&settings, &functions, &noises, 42, RouterBuild::default())
        .and_then(|builder| {
            builder.build(mcrs_minecraft_worldgen_density_router::RouterBlocks {
                default_block: mcrs_minecraft_chunk::VoxelId(1),
                default_fluid: mcrs_minecraft_chunk::VoxelId(86),
                water: mcrs_minecraft_chunk::VoxelId(86),
                lava: mcrs_minecraft_chunk::VoxelId(87),
            })
        })
        .expect("the beta noise router compiles");

    assert_eq!(terrain.router.noise.min_y, 0);
    assert_eq!(terrain.router.noise.height.get(), 128);

    let layout = ColumnLayout::new(-4, 24).expect("a column extent");

    let results = generate_column(
        0,
        0,
        layout,
        &terrain,
        &ColumnBiomes::Fixed(
            mcrs_minecraft_registry_fixtures::biome_id(
                mcrs_minecraft_registry_fixtures::test_registries(),
                "minecraft:plains",
            )
            .unwrap()
            .narrow()
            .unwrap(),
        ),
        &mut ColumnBlocks::new(layout),
        &mut FillWorker::default(),
    )
    .expect("the column samples its biomes");
    assert_eq!(results.len(), layout.sections().get() as usize);

    for (sy, result) in layout.section_ys().zip(results.iter()) {
        let section_min_y = sy * 16;
        let section_max_y = section_min_y + 16;
        let inside_range = section_min_y < 128 && section_max_y > 0;

        let (blocks, _biomes) = result.as_ref().expect("the column generated this section");

        if !inside_range {
            assert_eq!(
                non_air_block_count(blocks),
                0,
                "section sy={} (Y {}..{}) is outside beta noise range [0,128) but contains {} non-air blocks",
                sy,
                section_min_y,
                section_max_y,
                non_air_block_count(blocks),
            );
        }
    }
}
