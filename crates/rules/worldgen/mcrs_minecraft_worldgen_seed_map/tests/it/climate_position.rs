use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_dev_machine::workspace_root;
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_worldgen_density_function::{NoiseGeneratorSettings, SpawnTargetPoint};
use mcrs_minecraft_worldgen_density_router::{RouterBlocks, RouterBuild, RouterBuilder};
use mcrs_minecraft_worldgen_fixtures::{read, registry};
use mcrs_minecraft_worldgen_seed_map::climate_position;
use mcrs_voxel::ColumnPos;
use serde::Deserialize;

#[derive(Debug, Clone, PartialEq, Deserialize)]
struct StartColumn {
    world_preset: ResourceLocationBuf,
    seed: i64,
    spawn_target: Option<Vec<SpawnTargetPoint>>,
    position: [i32; 2],
    start_column: [i32; 2],
}

#[derive(Deserialize)]
struct Fixture {
    start_columns: Vec<StartColumn>,
}

#[derive(Deserialize)]
struct Preset {
    dimensions: Dimensions,
}

#[derive(Deserialize)]
struct Dimensions {
    #[serde(rename = "minecraft:overworld")]
    overworld: Dimension,
}

#[derive(Deserialize)]
struct Dimension {
    generator: Generator,
}

#[derive(Deserialize)]
struct Generator {
    settings: ResourceLocationBuf,
}

fn searched(case: &StartColumn) -> StartColumn {
    let preset: Preset = read("world_preset", &case.world_preset);
    let mut settings: NoiseGeneratorSettings = read(
        "noise_settings",
        &preset.dimensions.overworld.generator.settings,
    );
    if let Some(spawn_target) = &case.spawn_target {
        settings.spawn_target.clone_from(spawn_target);
    }
    let terrain = RouterBuilder::new(
        &settings,
        &registry("density_function"),
        &registry("noise"),
        case.seed.cast_unsigned(),
        RouterBuild::default(),
    )
    .and_then(|builder| {
        builder.build(RouterBlocks {
            default_block: VoxelId(1),
            default_fluid: VoxelId(2),
            water: VoxelId(2),
            lava: VoxelId(3),
        })
    })
    .expect("the noise router builds");
    let position = climate_position(&terrain.router);
    let column = ColumnPos::from(position);
    StartColumn {
        position: [position.x, position.z],
        start_column: [column.x, column.z],
        ..case.clone()
    }
}

#[test]
fn the_climate_search_names_the_start_column_of_each_world() {
    let path = workspace_root()
        .expect("the test runs inside the workspace")
        .join("docs/spec/fixtures/persistence/first-spawn.json");
    let fixture: Fixture = serde_json::from_slice(&std::fs::read(path).expect("the fixture"))
        .expect("the fixture parses");
    assert!(!fixture.start_columns.is_empty());
    let found: Vec<_> = fixture.start_columns.iter().map(searched).collect();
    assert_eq!(found, fixture.start_columns);
}
