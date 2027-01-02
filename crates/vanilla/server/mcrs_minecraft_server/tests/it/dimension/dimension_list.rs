use crate::support::test_registries;
use bevy_app::App;
use bevy_state::state::State;
use mcrs_minecraft_assets::AppState;
use mcrs_minecraft_dimension_key::dimension_keys::OVERWORLD;
use mcrs_minecraft_dimension_key::dimension_type_keys::OVERWORLD as OVERWORLD_TYPE;
use mcrs_minecraft_engine_columns::BlockHeightmapPredicates;
use mcrs_minecraft_engine_dimension::RunningDimensions;
use mcrs_minecraft_engine_dimensions::{DimensionStorage, DimensionTemplate};
use mcrs_minecraft_engine_host::FailedStart;
use mcrs_minecraft_engine_server::{DimensionWorldsPlugin, WorldFolder};
use mcrs_minecraft_environment::{WorldClock, WorldClocks};
use mcrs_minecraft_environment_key::registry_keys::WorldClock as WorldClockKey;
use mcrs_minecraft_light_engine::block_light::BlockLightRegistry;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_resource_id::Resolver;
use mcrs_minecraft_save::{WorldGenSettings, write_world_gen_settings};
use mcrs_minecraft_server::MinecraftServerPlugins;
use mcrs_minecraft_world_preset::DimensionRecipe;
use mcrs_minecraft_world_preset::dimension::{DimensionEntry, StructureGeneration};
use mcrs_minecraft_worldgen_flat::FlatGenerator;

use crate::support::{flat_without_layers, preset};

fn layerless_dimension(dimension_type: &str) -> DimensionEntry {
    DimensionEntry {
        dimension_type: crate::support::dimension_type(dimension_type),
        generator: flat_without_layers(),
        structures: StructureGeneration::On,
    }
}

pub(crate) fn scratch_world(tag: &str) -> std::path::PathBuf {
    let world = std::env::temp_dir().join(format!("mcrs-dimension-list-{tag}-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&world).unwrap();
    world
}

#[test]
fn save_supplies_dimension_list_and_startup_builds_tables() {
    let mut dimensions = preset("minecraft:normal");
    dimensions.insert(
        "test:extra".parse().unwrap(),
        layerless_dimension("minecraft:overworld"),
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

#[test]
fn a_server_list_opens_an_empty_overworld_and_refuses_another_storage() {
    let world = scratch_world("server-list");
    let started = |storage| {
        let empty = DimensionTemplate {
            storage,
            ..DimensionTemplate::new(FlatGenerator::default())
        };
        booted(DimensionWorldsPlugin {
            world: Some(WorldFolder::Save(world.clone())),
            dimensions: Some([(OVERWORLD.into(), empty)].into()),
            ..Default::default()
        })
    };

    let mut refused = started(DimensionStorage::Memory);
    refused.update();
    assert_eq!(
        refused.world().resource::<FailedStart>().0.to_string(),
        "the dimension minecraft:overworld does not open: the storage of the dimension is the \
         save of the world, and the template asks for the memory"
    );
    assert!(!world.join("level.dat").exists());
    drop(refused);

    let mut app = started(DimensionStorage::World);
    crate::support::update_until_open(&mut app);
    let recipes: Vec<_> = app
        .world_mut()
        .query::<&DimensionRecipe>()
        .iter(app.world())
        .cloned()
        .collect();
    let registries = app.world().resource::<CurrentRegistries>();
    assert_eq!(
        recipes,
        [DimensionRecipe {
            dimension_type: Resolver::id(&**registries, &OVERWORLD_TYPE.into()).unwrap(),
            generator: flat_without_layers(),
            seed: 0,
            structures: StructureGeneration::On,
        }]
    );
    drop(app);
    std::fs::remove_dir_all(world).unwrap();
}

fn booted(worlds: DimensionWorldsPlugin) -> App {
    booted_with(worlds, |_| {})
}

pub(crate) fn booted_with(worlds: DimensionWorldsPlugin, extend: fn(&mut App)) -> App {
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
    extend(&mut app);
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
    assert!(!registered.values().is_empty());
    assert_eq!(
        clocks.len(),
        registered.values().len(),
        "the clocks held after the first update differ from the registry's"
    );
    for (id, _, _) in registered.iter() {
        let id = mcrs_minecraft_resource_id::Id::<WorldClockKey>::checked(
            id.number(),
            registered.values().len(),
        )
        .unwrap();
        assert!(clocks.get(id).is_some(), "{id:?} is not seeded");
    }
}

fn spawned_dimensions(mut app: App) -> Vec<String> {
    crate::support::update_until_open(&mut app);
    app.world()
        .resource::<RunningDimensions>()
        .iter()
        .map(|dimension| dimension.key.as_str().to_owned())
        .collect()
}
