use bevy_app::{App, Plugin, PluginGroup};
use bevy_ecs::query::With;
use bevy_state::state::State;
use mcrs_minecraft_assets::AppState;
use mcrs_minecraft_dimension_key::registry_keys::Dimension;
use mcrs_minecraft_engine_cells::DimSubAppHandle;
use mcrs_minecraft_engine_dimension::{AddDimensionPlugins, RunningDimensions};
use mcrs_minecraft_engine_dimensions::StartList;
use mcrs_minecraft_engine_server::{DimensionWorldsPlugin, WorldFolder, runner};
use mcrs_minecraft_registry_fixtures::test_registries;
use mcrs_minecraft_resource::{ResourceKeyBuf, ResourceLocationBuf};
use mcrs_minecraft_save::{WorldGenSettings, write_world_gen_settings};
use mcrs_minecraft_server::MinecraftServerPlugins;
use mcrs_minecraft_vanilla_worldgen::StructuresPlugin;
use mcrs_minecraft_vanilla_worldgen_noise::WorldGeneration;
use mcrs_minecraft_world_preset::dimension::StructureGeneration;
use mcrs_minecraft_world_preset::world_preset::WorldPreset;
use mcrs_minecraft_worldgen_seed_map::SeedMap;
use std::sync::mpsc;
use std::time::Duration;

fn start_list_is_open(app: &App) -> bool {
    let running = app.world().resource::<RunningDimensions>();
    let mut listed = app.world().resource::<StartList>().iter();
    listed.all(|row| running.find(&row.key).is_some())
}

fn playing(plugins: impl PluginGroup) -> App {
    let mut app = App::new();
    app.add_plugins(plugins);
    play(&mut app);
    app
}

fn play(app: &mut App) {
    app.finish();
    app.cleanup();

    let mut reached_playing = false;
    for _ in 0..20_000 {
        app.update();
        runner::between_ticks(app);
        let plays = **app.world().resource::<State<AppState>>() == AppState::Playing;
        if plays && start_list_is_open(app) {
            reached_playing = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(reached_playing, "the server never opened its start list");
}

#[derive(Clone)]
struct ReportsLiveSets(mpsc::Sender<bool>);

impl Plugin for ReportsLiveSets {
    fn build(&self, _: &mut App) {}

    fn cleanup(&self, app: &mut App) {
        let seed_map = app.world().resource::<SeedMap>();
        let _ = self.0.send(seed_map.index().has_live_sets());
    }
}

fn assert_plans_without_structures(plugins: impl PluginGroup) {
    let (report, live) = mpsc::channel();
    let mut app = App::new();
    app.add_plugins(plugins);
    app.add_dimension_plugin(ReportsLiveSets(report));
    play(&mut app);
    let live: Vec<bool> = live.try_iter().collect();
    assert_eq!(live, [false; 3]);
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
    assert_plans_without_structures(plugins);
    std::fs::remove_dir_all(world).unwrap();
}

#[test]
fn a_server_without_the_structures_plugin_plans_none() {
    let plugins = MinecraftServerPlugins::embedded().build();
    assert_plans_without_structures(plugins.disable::<StructuresPlugin>());
}

#[test]
fn every_noise_dimension_reaches_its_sub_app_with_a_router() {
    let mut app = playing(MinecraftServerPlugins::embedded());

    assert!(
        app.world()
            .try_query::<&DimSubAppHandle>()
            .is_some_and(|mut dimensions| dimensions.iter(app.world()).next().is_some()),
        "the preset spawned no dimension"
    );
    let mut generated: Vec<String> = app
        .world_mut()
        .query_filtered::<&ResourceKeyBuf<Dimension>, With<WorldGeneration>>()
        .iter(app.world())
        .map(|key| key.location().to_string())
        .collect();
    generated.sort();
    assert_eq!(
        generated,
        [
            "minecraft:overworld",
            "minecraft:the_end",
            "minecraft:the_nether"
        ]
    );
}
