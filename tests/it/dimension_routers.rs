use bevy_app::{App, PluginGroup};
use bevy_ecs::query::With;
use bevy_state::state::State;
use mcrs_minecraft_assets::AppState;
use mcrs_minecraft_core::Baked;
use mcrs_minecraft_dimension_key::registry_keys::Dimension;
use mcrs_minecraft_engine_cells::DimCells;
use mcrs_minecraft_engine_server::{DimensionWorldsPlugin, WorldFolder, drain_dim_spawn_queue};
use mcrs_minecraft_registry_fixtures::test_registries;
use mcrs_minecraft_resource::{ResourceKeyBuf, ResourceLocationBuf};
use mcrs_minecraft_save::{WorldGenSettings, write_world_gen_settings};
use mcrs_minecraft_server::MinecraftServerPlugins;
use mcrs_minecraft_vanilla_worldgen::StructuresPlugin;
use mcrs_minecraft_vanilla_worldgen_noise::{DimensionPlans, WorldGeneration};
use mcrs_minecraft_world_preset::dimension::StructureGeneration;
use mcrs_minecraft_world_preset::world_preset::WorldPreset;
use std::time::Duration;

fn playing(plugins: impl PluginGroup) -> App {
    let mut app = App::new();
    app.add_plugins(plugins);
    app.finish();
    app.cleanup();

    let mut reached_playing = false;
    for _ in 0..20_000 {
        app.update();
        if **app.world().resource::<State<AppState>>() == AppState::Playing {
            reached_playing = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(reached_playing, "the server never reached Playing");
    app
}

fn assert_plans_without_structures(app: &App) {
    let plans = &app.world().resource::<Baked<DimensionPlans>>().0;
    assert_eq!(plans.len(), 3);
    for (dimension, plan) in plans {
        let structures = &plan.decoration.structures;
        assert!(structures.live.is_empty(), "{dimension} has a live set");
        assert!(
            structures.frozen.pools.is_empty(),
            "{dimension} holds a pool"
        );
        assert!(
            structures.frozen.templates.is_empty(),
            "{dimension} holds a template"
        );
    }
}

#[test]
fn a_saved_world_without_structures_plans_none() {
    let world = std::env::temp_dir().join(format!("mcrs-no-structures-{}", std::process::id()));
    std::fs::create_dir_all(&world).unwrap();
    let presets = test_registries().registry::<WorldPreset>().unwrap();
    let normal = presets
        .by_name(&ResourceLocationBuf::read("minecraft:normal").unwrap())
        .and_then(|id| presets.get(id))
        .unwrap();
    write_world_gen_settings(
        &world,
        &WorldGenSettings {
            seed: 0,
            dimensions: normal.dimensions.clone(),
            bonus_chest: false,
            generate_structures: false,
            legacy_custom_options: None,
        },
        test_registries(),
    )
    .unwrap();
    let mut plugins = MinecraftServerPlugins::embedded();
    plugins.worlds = DimensionWorldsPlugin {
        world: Some(WorldFolder::Save(world.clone())),
        structures: StructureGeneration::On,
        ..Default::default()
    };
    let app = playing(plugins);

    assert_plans_without_structures(&app);
    drop(app);
    std::fs::remove_dir_all(world).unwrap();
}

#[test]
fn a_server_without_the_structures_plugin_plans_none() {
    let plugins = MinecraftServerPlugins::embedded().build();
    assert_plans_without_structures(&playing(plugins.disable::<StructuresPlugin>()));
}

#[test]
fn every_noise_dimension_reaches_its_sub_app_with_a_router() {
    let mut app = playing(MinecraftServerPlugins::embedded());

    let plans = &app.world().resource::<Baked<DimensionPlans>>().0;
    for dimension in [
        "minecraft:overworld",
        "minecraft:the_nether",
        "minecraft:the_end",
    ] {
        let id = ResourceLocationBuf::read(dimension).unwrap();
        assert!(
            plans.contains_key(&id),
            "no router compiled for {dimension}; have {:?}",
            plans.keys().collect::<Vec<_>>()
        );
    }
    let block_of = |name: &str| {
        let id = ResourceLocationBuf::read(name).unwrap();
        let router = &plans[&id].terrain.terrain.router;
        (router.default_block_state, router.default_fluid_state)
    };
    assert_ne!(
        block_of("minecraft:overworld"),
        block_of("minecraft:the_nether"),
        "the overworld and the nether were given the same terrain block and fluid"
    );

    let expected = plans.len();
    drain_dim_spawn_queue(&mut app);

    assert!(
        app.world().resource::<DimCells>().labels().next().is_some(),
        "the preset spawned no dimension"
    );
    let generated: Vec<ResourceLocationBuf> = app
        .world_mut()
        .query_filtered::<&ResourceKeyBuf<Dimension>, With<WorldGeneration>>()
        .iter(app.world())
        .map(|key| key.location().clone())
        .collect();
    assert_eq!(
        generated.len(),
        expected,
        "{} of {expected} noise dimensions got a generation link",
        generated.len()
    );
}
