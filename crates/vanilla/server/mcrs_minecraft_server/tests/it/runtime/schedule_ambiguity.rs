use std::collections::BTreeMap;

use bevy_app::App;
use mcrs_minecraft_dimension_key::dimension_type_keys;
use mcrs_minecraft_engine_cells::DimSubAppHandle;
use mcrs_minecraft_server::MinecraftServerPlugins;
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
    plugins.worlds.dimensions = Some(BTreeMap::from([(
        "mcrs:ambiguity".parse().expect("a valid identifier"),
        crate::support::flat_template(dimension_type_keys::OVERWORLD),
    )]));
    app.add_plugins(plugins);
    app.finish();
    app.cleanup();
    let mut reports = ambiguous_schedules("server", app.world_mut());

    crate::support::open_start_list(&mut app);
    let dimension = app
        .world_mut()
        .query_filtered::<bevy_ecs::entity::Entity, bevy_ecs::query::With<DimSubAppHandle>>()
        .single(app.world())
        .expect("one dimension is spawned");
    let dimension_world = crate::host_app::world(&mut app, dimension);
    reports.extend(ambiguous_schedules("dimension", dimension_world));

    assert!(
        reports.is_empty(),
        "{}\nFor a dimension schedule, draw it with `cargo run -p mcrs_minecraft_schedule_graph -- \
         --schedule <name>`, click one of the two systems, then add an order.",
        reports.join("\n")
    );
}
