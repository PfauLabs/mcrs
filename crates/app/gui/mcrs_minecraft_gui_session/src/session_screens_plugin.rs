use bevy::input::InputSystems;
use bevy::prelude::*;
use mcrs_minecraft_client_connection::{ConnectionEnded, LeaveRequest};
use mcrs_minecraft_client_local_world::{LocalServerStopped, WorldTypes};
use mcrs_minecraft_client_session::JoinedGame;
use mcrs_minecraft_font::ClientLanguage;
use mcrs_minecraft_gui_menu::{
    Menu, MenuEvent, MenuEventKind, MenuInputSystems, lay_out_widget_screen, lays_out,
    spawned_without_menu,
};
use mcrs_minecraft_gui_menu_draw::MenuDrawSystems;
use mcrs_minecraft_gui_scene::{GuiPhase, GuiPointerSystems, layer_stale};
use mcrs_minecraft_gui_screen::{GuiFade, ScreenStack, TopScreen, despawn_without_entry};
use mcrs_minecraft_widget_kernel::WidgetEvent;

use crate::disconnected_screen::{self, DisconnectReason, DisconnectedScreen};
use crate::level_loading_screen::LevelLoadingScreen;
use crate::message_screen::{self, MessageLayer, MessageScreen};
use crate::reconfiguring_screen::{self, ReconfiguringScreen};
use crate::session_screens::{SessionSystems, follow_session};
use crate::title_draw::{self, TitleLayer};
use crate::title_plugin::show_title_screen;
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
            .add_observer(despawn_without_entry::<ReconfiguringScreen>)
            .add_systems(
                PreUpdate,
                (
                    follow_session
                        .run_if(
                            (|stack: Res<ScreenStack>| !stack.is_empty())
                                .or_else(any_component_removed::<JoinedGame>)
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
                        lay_out_widget_screen::<ReconfiguringScreen>
                            .run_if(lays_out::<ReconfiguringScreen>()),
                    )
                        .after(GuiPointerSystems)
                        .after(follow_session)
                        .before(MenuInputSystems),
                    follow_disconnected_screen
                        .run_if(on_message::<MenuEvent>)
                        .after(MenuInputSystems)
                        .before(show_title_screen),
                    follow_reconfiguring_screen
                        .run_if(on_message::<MenuEvent>)
                        .after(MenuInputSystems),
                ),
            )
            .add_systems(
                FixedUpdate,
                count_reconfiguring_ticks.run_if(any_with_component::<ReconfiguringScreen>),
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
                        lay_out_widget_screen::<ReconfiguringScreen>
                            .run_if(spawned_without_menu::<ReconfiguringScreen>()),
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

fn count_reconfiguring_ticks(
    mut screens: Query<(&mut ReconfiguringScreen, Option<&mut Menu>), With<TopScreen>>,
) {
    for (mut screen, menu) in &mut screens {
        if screen.tick()
            && let Some(mut menu) = menu
            && let Some(button) = menu.widgets.get_mut(reconfiguring_screen::DISCONNECT)
        {
            button.active = true;
        }
    }
}

fn follow_reconfiguring_screen(
    mut events: MessageReader<MenuEvent>,
    screens: Query<(), With<ReconfiguringScreen>>,
    mut leave: MessageWriter<LeaveRequest>,
) {
    for event in events.read() {
        if screens.contains(event.screen)
            && let MenuEventKind::Widget(WidgetEvent::Activated {
                widget: reconfiguring_screen::DISCONNECT,
                ..
            }) = event.kind
        {
            leave.write(LeaveRequest);
        }
    }
}
