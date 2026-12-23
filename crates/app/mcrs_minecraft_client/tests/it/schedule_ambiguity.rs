use std::net::{Ipv4Addr, SocketAddr};

use bevy::app::{TaskPoolOptions, TaskPoolPlugin};
use bevy::asset::io::AssetSourceId;
use bevy::input::InputPlugin;
use bevy::prelude::*;
use bevy::state::app::StatesPlugin;
use bevy::time::TimePlugin;
use bevy::window::{ExitCondition, WindowPlugin};
use mcrs_minecraft_assets::packs::PackRoots;
use mcrs_minecraft_client::ClientPlugins;
use mcrs_minecraft_client::config::Knobs;
use mcrs_minecraft_client_connection::JoinRequest;
use mcrs_minecraft_client_headless::ClientCorePlugins;
use mcrs_minecraft_client_session::{ClientRegistriesPlugin, asset_source};
use mcrs_minecraft_gui_screen::GuiScreenPlugin;
use mcrs_minecraft_registry_fixtures::test_packs;
use mcrs_schedule_fixtures::ambiguous_schedules;

fn pack_roots() -> PackRoots {
    let assets = std::fs::canonicalize("../../..")
        .unwrap()
        .join("assets")
        .display()
        .to_string();
    let vanilla = mcrs_minecraft_client_jar::vanilla_dir()
        .expect("the vanilla data pack is installed")
        .to_owned();
    PackRoots { assets, vanilla }
}

fn core_app(extra: impl FnOnce(&mut App)) -> App {
    let roots = pack_roots();
    let mut app = App::new();
    app.add_plugins((
        TaskPoolPlugin {
            task_pool_options: TaskPoolOptions::with_num_threads(2),
        },
        TimePlugin,
    ))
    .register_asset_source(AssetSourceId::Default, asset_source(&roots))
    .add_plugins((
        AssetPlugin {
            file_path: roots.assets,
            watch_for_changes_override: Some(false),
            ..default()
        },
        ClientCorePlugins {
            join: Some(JoinRequest {
                server: SocketAddr::from((Ipv4Addr::LOCALHOST, 25565)),
                username: "Player".to_owned(),
                profile_id: None,
                view_distance: 2,
            }),
            account: None,
        }
        .set(ClientRegistriesPlugin {
            local_corpus: Some(test_packs()),
            ..default()
        }),
    ));
    extra(&mut app);
    app.finish();
    app.cleanup();
    app
}

#[test]
fn headless_core_has_no_ambiguous_schedules() {
    let mut app = core_app(|_| {});
    let reports = ambiguous_schedules("client-core", app.world_mut());
    assert!(reports.is_empty(), "\n{}", reports.join("\n\n"));
}

#[test]
fn client_plugins_have_no_ambiguous_schedules() {
    let knobs = Knobs::default();
    let mut app = core_app(|app| {
        app.add_plugins((
            StatesPlugin,
            InputPlugin,
            TransformPlugin,
            WindowPlugin {
                primary_window: None,
                exit_condition: ExitCondition::DontExit,
                ..default()
            },
            GuiScreenPlugin,
            knobs.gui(),
            ClientPlugins(knobs.clone()),
        ));
    });
    let reports = ambiguous_schedules("client", app.world_mut());
    assert!(reports.is_empty(), "\n{}", reports.join("\n\n"));
}
