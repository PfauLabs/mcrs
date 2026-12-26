use bevy::prelude::*;
use mcrs_minecraft_client_connection::LeaveRequest;
use mcrs_minecraft_client_local_world::{ReadWorldList, WorldList};
use mcrs_minecraft_client_options::ClientOptions;
use mcrs_minecraft_client_session::LocalPlayer;
use mcrs_minecraft_gui_fixtures::gui_test_app::menu_app;
use mcrs_minecraft_gui_menu_draw::MenuDrawPlugin;
use mcrs_minecraft_gui_options::{AccessibilitySettingsScreen, OptionsPlugin, OptionsScreen};
use mcrs_minecraft_gui_screen::{ScreenStack, WorldShown};
use mcrs_minecraft_gui_session::{
    DisconnectedScreen, LevelLoadingScreen, MessageScreen, ScreenMessage, SessionScreensPlugin,
    TitlePlugin, TitleScreen,
};
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_save::{ListedLevel, WorldSummary};
use time::UtcOffset;

use crate::create_world_screen::{CreateWorldParent, CreateWorldScreen};
use crate::delete_world_screen::DeleteWorldScreen;
use crate::select_world_screen::SelectWorldScreen;
use crate::world_list_error_screen::WorldListErrorScreen;
use crate::worlds_plugin::WorldsPlugin;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stacked {
    SelectWorld,
    DeleteWorld,
    CreateWorld(CreateWorldParent),
    WorldListError,
    Message(ScreenMessage),
    Title,
    LevelLoading,
    Disconnected,
    Options,
    AccessibilitySettings,
    Other,
}

pub(crate) fn game_app() -> App {
    let mut app = menu_app();
    app.add_plugins((
        MenuDrawPlugin,
        OptionsPlugin,
        TitlePlugin,
        SessionScreensPlugin,
        WorldsPlugin {
            preselected_world: None,
            utc_offset: UtcOffset::UTC,
            singleplayer: true,
        },
    ))
    .add_message::<LeaveRequest>()
    .init_resource::<ClientOptions>();
    app.world_mut().spawn(LocalPlayer);
    app.update();
    app
}

pub(crate) fn title_app() -> App {
    let mut app = game_app();
    let player = app
        .world_mut()
        .query_filtered::<Entity, With<LocalPlayer>>()
        .single(app.world())
        .unwrap();
    app.world_mut().despawn(player);
    app.insert_resource(WorldShown::Hidden);
    app.update();
    app
}

pub(crate) fn top(app: &App) -> Stacked {
    stacked(app).last().copied().unwrap_or(Stacked::Other)
}

pub(crate) fn stacked(app: &App) -> Vec<Stacked> {
    let world = app.world();
    let screen = |entity: Entity| {
        let entity = world.entity(entity);
        if entity.contains::<SelectWorldScreen>() {
            Stacked::SelectWorld
        } else if entity.contains::<DeleteWorldScreen>() {
            Stacked::DeleteWorld
        } else if let Some(screen) = entity.get::<CreateWorldScreen>() {
            Stacked::CreateWorld(screen.parent)
        } else if entity.contains::<WorldListErrorScreen>() {
            Stacked::WorldListError
        } else if let Some(MessageScreen(message)) = entity.get::<MessageScreen>() {
            Stacked::Message(*message)
        } else if entity.contains::<TitleScreen>() {
            Stacked::Title
        } else if entity.contains::<LevelLoadingScreen>() {
            Stacked::LevelLoading
        } else if entity.contains::<DisconnectedScreen>() {
            Stacked::Disconnected
        } else if entity.contains::<OptionsScreen>() {
            Stacked::Options
        } else if entity.contains::<AccessibilitySettingsScreen>() {
            Stacked::AccessibilitySettings
        } else {
            Stacked::Other
        }
    };
    world.resource::<ScreenStack>().iter().map(screen).collect()
}

pub(crate) fn world(folder_id: &str, name: &str, locked: bool, world_version: i32) -> WorldSummary {
    WorldSummary {
        folder_id: folder_id.to_owned(),
        last_played: Some(1_794_668_820_000),
        locked,
        level: Some(ListedLevel {
            level_name: name.to_owned(),
            version_name: "1.0".to_owned(),
            world_version,
            storage_version: 19133,
            game_type: 0,
            hardcore: false,
            allow_commands: false,
            experimental: false,
            host: None,
        }),
    }
}

pub(crate) fn world_types() -> Vec<ResourceLocationBuf> {
    ["minecraft:normal", "minecraft:flat", "minecraft:amplified"]
        .map(|name| ResourceLocationBuf::read(name).unwrap())
        .to_vec()
}

pub(crate) fn read_like_the_store(
    mut reads: MessageReader<ReadWorldList>,
    mut list: ResMut<WorldList>,
) {
    if reads.read().count() > 0 {
        list.set_if_neq(WorldList::Reading);
    }
}
