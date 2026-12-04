use bevy_app::App;
use mcrs_minecraft_game_registries::registry_load::{declared_registries, loaded_names, sent_by};
use mcrs_minecraft_registries::CurrentRegistries;

pub fn the_running_app_numbers_world_registries_as_the_loader_does(app: &App) {
    let set = app.world().resource::<CurrentRegistries>();
    let world_registries = declared_registries(false);

    let mut snapshots = 0;
    for (registry, entries) in sent_by(set, false)
        .registries
        .into_iter()
        .filter(|(registry, _)| world_registries.contains(registry.as_str()))
    {
        let registry = registry.as_str();
        assert_eq!(
            entries
                .iter()
                .map(|(name, _)| name.to_string())
                .collect::<Vec<_>>(),
            loaded_names(set, registry),
            "{registry}: the synced registry numbers the entries differently from the loader"
        );
        snapshots += 1;
    }
    assert!(snapshots > 0, "no synced world registry was compared");
}
