use bevy::input::InputSystems;
use bevy::prelude::*;
use mcrs_minecraft_client_local_world::{LocalServerStopped, WorldTypes};
use mcrs_minecraft_font::ClientLanguage;
use mcrs_minecraft_gui_menu::{
    Menu, MenuEvent, MenuEventKind, MenuInputSystems, lay_out_widget_screen, lays_out,
    spawned_without_menu,
};
use mcrs_minecraft_gui_menu_draw::MenuDrawSystems;
use mcrs_minecraft_gui_scene::{GuiPhase, GuiPointerSystems, layer_stale};
use mcrs_minecraft_gui_screen::{GuiFade, ScreenStack, TopScreen, despawn_without_entry};
use mcrs_minecraft_network::client::ConnectionEnded;
use mcrs_minecraft_widget_kernel::WidgetEvent;

use crate::disconnected_screen::{self, DisconnectedScreen};
use crate::level_loading_screen::LevelLoadingScreen;
use crate::message_screen::{self, MessageLayer, MessageScreen};
use crate::session_screens::{DisconnectReason, SessionSystems, follow_session};
use crate::show_title_screen::show_title_screen;
use crate::title_draw::{self, TitleLayer};
use crate::title_screen::TitleScreen;

pub struct SessionScreensPlugin;

impl Plugin for SessionScreensPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<GuiFade>()
            .init_resource::<DisconnectReason>()
            .add_message::<LocalServerStopped>()
            .add_message::<ConnectionEnded>()
            .add_observer(despawn_without_entry::<DisconnectedScreen>)
            .add_observer(despawn_without_entry::<LevelLoadingScreen>)
            .add_observer(despawn_without_entry::<MessageScreen>)
            .add_systems(
                PreUpdate,
                (
                    follow_session
                        .run_if(
                            (|stack: Res<ScreenStack>| !stack.is_empty())
                                .or_else(on_message::<ConnectionEnded>)
                                .or_else(on_message::<LocalServerStopped>),
                        )
                        .in_set(SessionSystems)
                        .after(InputSystems)
                        .before(MenuInputSystems),
                    (
                        lay_out_widget_screen::<DisconnectedScreen>
                            .run_if(lays_out::<DisconnectedScreen>()),
                        lay_out_widget_screen::<LevelLoadingScreen>
                            .run_if(lays_out::<LevelLoadingScreen>()),
                        lay_out_widget_screen::<MessageScreen>.run_if(lays_out::<MessageScreen>()),
                    )
                        .after(GuiPointerSystems)
                        .after(follow_session)
                        .before(MenuInputSystems),
                    follow_disconnected_screen
                        .run_if(on_message::<MenuEvent>)
                        .after(MenuInputSystems)
                        .before(show_title_screen),
                ),
            )
            .add_systems(
                PostUpdate,
                (
                    (
                        lay_out_widget_screen::<DisconnectedScreen>
                            .run_if(spawned_without_menu::<DisconnectedScreen>()),
                        lay_out_widget_screen::<LevelLoadingScreen>
                            .run_if(spawned_without_menu::<LevelLoadingScreen>()),
                        lay_out_widget_screen::<MessageScreen>
                            .run_if(spawned_without_menu::<MessageScreen>()),
                    )
                        .before(GuiPhase::Draw),
                    (
                        message_screen::draw.run_if(
                            layer_stale::<MessageLayer>()
                                .or_else(resource_changed::<ScreenStack>)
                                .or_else(resource_exists_and_changed::<WorldTypes>)
                                .or_else(resource_exists_and_changed::<ClientLanguage>),
                        ),
                        title_draw::draw.run_if(layer_stale::<TitleLayer>()),
                    )
                        .chain()
                        .after(MenuDrawSystems)
                        .in_set(GuiPhase::Draw),
                    title_draw::project_title_fade
                        .in_set(GuiPhase::Draw)
                        .run_if(
                            any_match_filter::<(With<TitleScreen>, With<TopScreen>, With<Menu>)>
                                .or_else(resource_changed::<ScreenStack>),
                        ),
                ),
            );
    }
}

pub(crate) fn follow_disconnected_screen(
    mut events: MessageReader<MenuEvent>,
    screens: Query<(), With<DisconnectedScreen>>,
    mut commands: Commands,
) {
    for event in events.read() {
        if screens.contains(event.screen)
            && let MenuEventKind::Widget(WidgetEvent::Activated {
                widget: disconnected_screen::BACK,
                ..
            }) = event.kind
        {
            commands.entity(event.screen).try_despawn();
        }
    }
}
