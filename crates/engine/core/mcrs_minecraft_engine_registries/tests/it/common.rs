use bevy_app::{App, Plugins, TaskPoolPlugin};
use bevy_asset::AssetPlugin;
use bevy_state::app::StatesPlugin;
use bevy_state::state::State;
use mcrs_minecraft_assets::AppState;
use mcrs_minecraft_assets::packs::{PackLayering, PackRoots};
use mcrs_minecraft_client_jar::installed_vanilla;
use mcrs_minecraft_engine_registries::RegistryLoadPlugin;
use mcrs_minecraft_registry_fixtures::assets;
use mcrs_minecraft_registry_load::RegistryAdditions;

pub fn pack_roots() -> PackRoots {
    PackRoots {
        assets: assets().unwrap().to_string_lossy().into_owned(),
        vanilla: installed_vanilla()
            .expect("the vanilla data pack is installed")
            .clone(),
    }
}

pub fn pack_layering() -> PackLayering {
    PackLayering {
        local_packs: vec!["mcrs".to_owned(), "beta".to_owned()],
        builtin: mcrs_minecraft_worldgen_builtin::asset,
    }
}

fn register_packs(app: &mut App) {
    let layering = pack_layering();
    app.world_mut()
        .get_resource_or_init::<RegistryAdditions>()
        .local_packs
        .extend(layering.local_packs.iter().cloned());
    mcrs_minecraft_assets::packs::register_pack_sources(app, &pack_roots(), &layering);
}

pub fn run_to_playing() -> App {
    std::env::set_current_dir(std::fs::canonicalize("../../../..").unwrap()).unwrap();
    let _ = tracing_subscriber::fmt()
        .with_ansi(false)
        .with_test_writer()
        .try_init();

    let mut app = App::new();
    app.add_plugins(TaskPoolPlugin {
        task_pool_options: bevy_app::TaskPoolOptions::with_num_threads(2),
    });
    app.add_plugins(StatesPlugin);
    register_packs(&mut app);
    app.add_plugins(AssetPlugin {
        watch_for_changes_override: Some(false),
        ..Default::default()
    });
    app.add_plugins(mcrs_minecraft_assets::MinecraftCorePlugin);
    app.add_plugins(RegistryLoadPlugin);
    mcrs_minecraft_worldgen_builtin::add_vanilla_worldgen(
        &mut app.world_mut().get_resource_or_init::<RegistryAdditions>(),
    )
    .unwrap();
    app.finish();
    app.cleanup();

    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(120);
    loop {
        app.update();
        if *app.world().resource::<State<AppState>>().get() == AppState::Playing {
            return app;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "never reached Playing"
        );
    }
}

pub fn plugin_app<M>(plugins: impl Plugins<M>) -> App {
    let mut app = App::new();
    app.add_plugins(TaskPoolPlugin::default());
    app.add_plugins(StatesPlugin);
    register_packs(&mut app);
    app.add_plugins(AssetPlugin {
        watch_for_changes_override: Some(false),
        ..Default::default()
    });
    app.add_plugins(mcrs_minecraft_assets::MinecraftCorePlugin);
    app.add_plugins(plugins);
    app.add_plugins(RegistryLoadPlugin);
    mcrs_minecraft_worldgen_builtin::add_vanilla_worldgen(
        &mut app.world_mut().get_resource_or_init::<RegistryAdditions>(),
    )
    .unwrap();
    app.finish();
    app.cleanup();
    app
}
