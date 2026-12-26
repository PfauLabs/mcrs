use bevy::prelude::*;
use mcrs_minecraft_client_connection::LeaveRequest;
use mcrs_minecraft_client_session::LocalPlayer;
use mcrs_minecraft_client_world::request_respawn::RequestRespawn;
use mcrs_minecraft_gui_fixtures::gui_test_app::menu_app;
use mcrs_minecraft_gui_menu_draw::MenuDrawPlugin;
use mcrs_minecraft_gui_render::{BackdropLayer, project_backdrop};
use mcrs_minecraft_gui_scene::{GuiLayer, GuiPhase, GuiQuad};
use mcrs_minecraft_gui_screen::ScreenStack;
use mcrs_minecraft_render_panorama::PanoramaView;

use crate::death_screen::DeathScreen;
use crate::pause_overlay::PauseOverlay;
use crate::pause_plugin::PausePlugin;
use crate::pause_screen::PauseScreen;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stacked {
    Death,
    Pause,
    PauseOverlay,
    Other,
}

pub(crate) fn in_world_app() -> App {
    let mut app = menu_app();
    app.add_plugins((MenuDrawPlugin, PausePlugin))
        .add_message::<LeaveRequest>()
        .add_message::<RequestRespawn>();
    app.world_mut().spawn(LocalPlayer);
    app.update();
    app
}

pub(crate) fn stacked(app: &App) -> Vec<Stacked> {
    let world = app.world();
    let screen = |entity: Entity| {
        let entity = world.entity(entity);
        if entity.contains::<DeathScreen>() {
            Stacked::Death
        } else if entity.contains::<PauseScreen>() {
            Stacked::Pause
        } else if entity.contains::<PauseOverlay>() {
            Stacked::PauseOverlay
        } else {
            Stacked::Other
        }
    };
    world.resource::<ScreenStack>().iter().map(screen).collect()
}

pub(crate) fn add_backdrop(app: &mut App) {
    app.init_resource::<PanoramaView>()
        .add_systems(PostUpdate, project_backdrop.in_set(GuiPhase::Draw));
}

pub(crate) fn backdrop_quads(app: &mut App) -> Vec<GuiQuad> {
    let top = app.world().resource::<ScreenStack>().top().unwrap();
    let world = app.world_mut();
    world
        .query_filtered::<(&ChildOf, &GuiLayer), With<BackdropLayer>>()
        .iter(world)
        .filter(|(parent, _)| parent.parent() == top)
        .flat_map(|(_, layer)| layer.quads().to_vec())
        .collect()
}
