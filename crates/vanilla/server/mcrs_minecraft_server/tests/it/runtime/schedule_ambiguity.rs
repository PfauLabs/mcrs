use std::collections::BTreeMap;

use bevy_app::App;
use mcrs_minecraft_dimension_key::dimension_type_keys;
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
    let dimensions =
        crate::host_app::look_when_built(&mut app, |world| ambiguous_schedules("dimension", world));
    app.finish();
    app.cleanup();
    let mut reports = ambiguous_schedules("server", app.world_mut());

    crate::support::open_start_list(&mut app);
    let [dimension] = dimensions
        .try_iter()
        .collect::<Vec<_>>()
        .try_into()
        .expect("one dimension is built");
    reports.extend(dimension);

    assert!(
        reports.is_empty(),
        "{}\nFor a dimension schedule, draw it with `cargo run -p mcrs_minecraft_schedule_graph -- \
         --schedule <name>`, click one of the two systems, then add an order.",
        reports.join("\n")
    );
}
