use bevy::input::InputSystems;
use bevy::prelude::*;
use mcrs_minecraft_client_connection::{
    ConnectionEnd, ConnectionEnded, LeaveRequest, close_connection_later,
};
use mcrs_minecraft_client_local_world::{LocalServerStopped, WorldTypes};
use mcrs_minecraft_client_session::JoinedGame;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_font::ClientLanguage;
use mcrs_minecraft_gui_menu::{
    Menu, MenuEvent, MenuEventKind, MenuInputSystems, WidgetScreenLayoutSystems, add_widget_screen,
};
use mcrs_minecraft_gui_menu_draw::MenuDrawSystems;
use mcrs_minecraft_gui_scene::{GuiPhase, layer_stale};
use mcrs_minecraft_gui_screen::{GuiFade, ScreenStack, TopScreen};
use mcrs_minecraft_protocol::configuration::ClientboundCodeOfConduct;
use mcrs_minecraft_text::Text;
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
        add_widget_screen::<DisconnectedScreen>(app);
        add_widget_screen::<LevelLoadingScreen>(app);
        add_widget_screen::<MessageScreen>(app);
        add_widget_screen::<ReconfiguringScreen>(app);
        app.init_resource::<GuiFade>()
            .init_resource::<DisconnectReason>()
            .add_message::<LocalServerStopped>()
            .add_message::<ConnectionEnded>()
            .add_observer(on_code_of_conduct)
            .configure_sets(PreUpdate, WidgetScreenLayoutSystems.after(SessionSystems))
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

fn on_code_of_conduct(event: On<Received<ClientboundCodeOfConduct<'static>>>, commands: Commands) {
    close_connection_later(
        commands,
        event.entity,
        ConnectionEnd::JoinFailed(Text::plain(
            "This server asks you to accept its code of conduct, and this client cannot show it.",
        )),
    );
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
