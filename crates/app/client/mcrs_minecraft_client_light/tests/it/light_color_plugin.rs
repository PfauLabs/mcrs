use bevy::app::{App, TaskPoolPlugin};
use bevy::asset::AssetPlugin;
use mcrs_minecraft_client_light::LightColorPlugin;
use mcrs_minecraft_light_color::colors::LightColors;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_registry_fixtures::{test_corpus, test_registries};
use std::time::{Duration, Instant};

fn wait_for_tables(app: &mut App) {
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut ready = false;
    while Instant::now() < deadline {
        app.update();
        if app.world().get_resource::<LightColors>().is_some() {
            ready = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(ready, "light tables did not load in time");
}

#[test]
fn the_plugin_loads_the_colour_table_asynchronously() {
    let mut app = App::new();
    app.add_plugins((
        TaskPoolPlugin::default(),
        AssetPlugin {
            watch_for_changes_override: Some(false),
            ..Default::default()
        },
    ));
    let (blocks, _) = test_corpus();
    app.insert_resource(blocks.clone());
    app.insert_resource(CurrentRegistries::new(test_registries().clone()));
    app.add_plugins(LightColorPlugin);
    wait_for_tables(&mut app);
    let colors = app
        .world()
        .get_resource::<LightColors>()
        .expect("the colour table after async load");
    assert_eq!(colors.type_count(), 14, "13 colours and the default");
}

#[test]
fn changing_registries_again_supersedes_pending_loads_and_reloads_tables() {
    let mut app = App::new();
    app.add_plugins((
        TaskPoolPlugin::default(),
        AssetPlugin {
            watch_for_changes_override: Some(false),
            ..Default::default()
        },
    ));
    let (blocks, _) = test_corpus();
    app.insert_resource(blocks.clone());
    app.insert_resource(CurrentRegistries::new(test_registries().clone()));
    app.add_plugins(LightColorPlugin);
    app.update();
    app.world_mut().remove_resource::<LightColors>();
    app.world_mut()
        .insert_resource(CurrentRegistries::new(test_registries().clone()));
    wait_for_tables(&mut app);
    let colors = app.world().resource::<LightColors>();
    assert_eq!(colors.type_count(), 14);
}
