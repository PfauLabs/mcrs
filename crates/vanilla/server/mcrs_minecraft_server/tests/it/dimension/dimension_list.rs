use bevy_app::App;
use bevy_state::state::State;
use mcrs_minecraft_assets::AppState;
use mcrs_minecraft_engine_columns::BlockHeightmapPredicates;
use mcrs_minecraft_engine_dimensions::DimSpawnQueue;
use mcrs_minecraft_engine_server::{DimensionWorldsPlugin, WorldFolder};
use mcrs_minecraft_environment::{WorldClock, WorldClocks};
use mcrs_minecraft_environment_key::registry_keys::WorldClock as WorldClockKey;
use mcrs_minecraft_light_engine::block_light::BlockLightRegistry;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_registry_fixtures::test_registries;
use mcrs_minecraft_save::{WorldGenSettings, write_world_gen_settings};
use mcrs_minecraft_server::MinecraftServerPlugins;
use mcrs_minecraft_world_preset::chunk_generator::ChunkGenerator;
use mcrs_minecraft_world_preset::dimension::{DimensionEntry, StructureGeneration};

use crate::support::preset;

fn debug_dimension(dimension_type: &str) -> DimensionEntry {
    DimensionEntry {
        dimension_type: crate::support::dimension_type(dimension_type),
        generator: ChunkGenerator::Debug,
        structures: StructureGeneration::On,
    }
}

fn scratch_world(tag: &str) -> std::path::PathBuf {
    let world = std::env::temp_dir().join(format!("mcrs-dimension-list-{tag}-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&world).unwrap();
    world
}

#[test]
fn save_supplies_dimension_list_and_startup_builds_tables() {
    let mut dimensions = preset("minecraft:normal");
    dimensions.insert(
        "test:extra".parse().unwrap(),
        debug_dimension("minecraft:overworld"),
    );
    let world = scratch_world("save");
    write_world_gen_settings(
        &world,
        &WorldGenSettings {
            seed: 3,
            dimensions,
            bonus_chest: false,
            generate_structures: true,
            legacy_custom_options: None,
        },
        test_registries(),
    )
    .unwrap();

    let mut app = booted(DimensionWorldsPlugin {
        world: Some(WorldFolder::Save(world.clone())),
        preset: "test:absent".to_owned(),
        ..Default::default()
    });
    app.update();
    the_startup_tables_and_clocks_exist_after_the_first_update(&app);
    let spawned = spawned_dimensions(app);
    assert_eq!(
        spawned,
        [
            "minecraft:overworld",
            "minecraft:the_nether",
            "minecraft:the_end",
            "test:extra"
        ]
    );
    std::fs::remove_dir_all(world).unwrap();
}

fn booted(worlds: DimensionWorldsPlugin) -> App {
    let mut plugins = MinecraftServerPlugins {
        worlds,
        ..MinecraftServerPlugins::embedded()
    };
    plugins.core.asset_path = Some(
        std::fs::canonicalize("../../../..")
            .unwrap()
            .join("assets")
            .display()
            .to_string(),
    );
    plugins.network.announce_on_lan = false;
    let mut app = App::new();
    app.add_plugins(plugins);
    app.finish();
    app.cleanup();
    app
}

fn the_startup_tables_and_clocks_exist_after_the_first_update(app: &App) {
    assert_ne!(
        *app.world().resource::<State<AppState>>().get(),
        AppState::Playing,
        "the update must not have reached Playing, or it proves nothing about Startup"
    );
    assert!(
        app.world().get_resource::<BlockLightRegistry>().is_some(),
        "no block light table after the first update"
    );
    assert!(
        app.world()
            .get_resource::<BlockHeightmapPredicates>()
            .is_some(),
        "no heightmap predicates after the first update"
    );
    let clocks = app.world().resource::<WorldClocks>();
    let registered = app
        .world()
        .resource::<CurrentRegistries>()
        .registry::<WorldClock>()
        .expect("the world clock registry is loaded");
    assert!(!registered.is_empty());
    assert_eq!(
        clocks.len(),
        registered.len(),
        "the clocks held after the first update differ from the registry's"
    );
    for (id, _, _) in registered.iter() {
        let id =
            mcrs_minecraft_resource_id::Id::<WorldClockKey>::checked(id.number(), registered.len())
                .unwrap();
        assert!(clocks.get(id).is_some(), "{id:?} is not seeded");
    }
}

fn spawned_dimensions(mut app: App) -> Vec<String> {
    crate::support::update_until_playing(&mut app);
    app.world()
        .resource::<DimSpawnQueue>()
        .0
        .iter()
        .map(|request| request.dimension.as_str().to_owned())
        .collect()
}
