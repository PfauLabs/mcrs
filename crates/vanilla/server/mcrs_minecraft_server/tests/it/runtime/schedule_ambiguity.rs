use bevy_app::App;
use mcrs_minecraft_engine_cells::DimSubAppHandle;
use mcrs_minecraft_engine_server::drain_dim_spawn_queue;
use mcrs_minecraft_server::MinecraftServerPlugins;
use mcrs_minecraft_world_preset::chunk_generator::ChunkGenerator;
use mcrs_minecraft_world_preset::dimension::{DimensionEntry, Dimensions, StructureGeneration};
use mcrs_schedule_fixtures::ambiguous_schedules;

#[test]
fn no_simulation_schedule_has_an_unordered_conflicting_pair() {
    let mut app = App::new();
    let mut plugins = MinecraftServerPlugins::embedded();
    plugins.core.asset_path = Some(
        std::fs::canonicalize("../../../..")
            .unwrap()
            .join("assets")
            .display()
            .to_string(),
    );
    plugins.network.announce_on_lan = false;
    plugins.worlds.dimensions = Some(Dimensions::from([(
        "mcrs:ambiguity".parse().expect("a valid identifier"),
        DimensionEntry {
            dimension_type: crate::support::dimension_type("minecraft:overworld"),
            generator: ChunkGenerator::Debug,
            structures: StructureGeneration::On,
        },
    )]));
    app.add_plugins(plugins);
    app.finish();
    app.cleanup();
    let mut reports = ambiguous_schedules("server", app.world_mut());

    crate::support::update_until_playing(&mut app);
    drain_dim_spawn_queue(&mut app);
    let dimension = app
        .world_mut()
        .query_filtered::<bevy_ecs::entity::Entity, bevy_ecs::query::With<DimSubAppHandle>>()
        .single(app.world())
        .expect("one dimension is spawned");
    let dimension_world = crate::host_app::world(&mut app, dimension);
    reports.extend(ambiguous_schedules("dimension", dimension_world));

    assert!(reports.is_empty(), "{}", reports.join("\n"));
}
