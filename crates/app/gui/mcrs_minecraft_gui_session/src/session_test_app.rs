use bevy::prelude::*;
use mcrs_minecraft_client_connection::LeaveRequest;
use mcrs_minecraft_client_session::LocalPlayer;
use mcrs_minecraft_gui_fixtures::gui_test_app::menu_app;
use mcrs_minecraft_gui_menu_draw::MenuDrawPlugin;
use mcrs_minecraft_gui_screen::ScreenStack;

use crate::disconnected_screen::DisconnectedScreen;
use crate::level_loading_screen::LevelLoadingScreen;
use crate::message_screen::{MessageScreen, ScreenMessage};
use crate::reconfiguring_screen::ReconfiguringScreen;
use crate::session_screens_plugin::SessionScreensPlugin;
use crate::title_plugin::TitlePlugin;
use crate::title_screen::TitleScreen;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stacked {
    Title,
    LevelLoading,
    Reconfiguring,
    Disconnected,
    Message(ScreenMessage),
    Other,
}

pub(crate) fn session_app() -> App {
    let mut app = menu_app();
    app.add_plugins((MenuDrawPlugin, TitlePlugin, SessionScreensPlugin))
        .add_message::<LeaveRequest>();
    app.world_mut().spawn(LocalPlayer);
    app.update();
    app
}

pub(crate) fn stacked(app: &App) -> Vec<Stacked> {
    let world = app.world();
    let screen = |entity: Entity| {
        let entity = world.entity(entity);
        if let Some(MessageScreen(message)) = entity.get::<MessageScreen>() {
            Stacked::Message(*message)
        } else if entity.contains::<TitleScreen>() {
            Stacked::Title
        } else if entity.contains::<LevelLoadingScreen>() {
            Stacked::LevelLoading
        } else if entity.contains::<ReconfiguringScreen>() {
            Stacked::Reconfiguring
        } else if entity.contains::<DisconnectedScreen>() {
            Stacked::Disconnected
        } else {
            Stacked::Other
        }
    };
    world.resource::<ScreenStack>().iter().map(screen).collect()
}

pub(crate) fn top(app: &App) -> Stacked {
    stacked(app).last().copied().unwrap_or(Stacked::Other)
}
