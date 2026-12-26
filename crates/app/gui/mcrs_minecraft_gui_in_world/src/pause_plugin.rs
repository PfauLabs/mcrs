use crate::pause_overlay::PauseOverlay;
use crate::pause_screen::{self, PauseScreen};
use bevy::input::common_conditions::input_just_pressed;
use bevy::prelude::*;
use bevy::window::{CursorOptions, PrimaryWindow, WindowFocused};
use core::time::Duration;
use mcrs_minecraft_client_connection::LeaveRequest;
use mcrs_minecraft_client_connection::PlayConnection;
use mcrs_minecraft_client_local_world::LocalServer;
use mcrs_minecraft_client_options::ClientOptions;
use mcrs_minecraft_client_session::JoinedGame;
use mcrs_minecraft_client_session::LocalPlayer;
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_entity_visual::SyncedData;
use mcrs_minecraft_gui_menu::Menu;
use mcrs_minecraft_gui_menu::MenuEvent;
use mcrs_minecraft_gui_menu::MenuEventKind;
use mcrs_minecraft_gui_menu::MenuInputSystems;
use mcrs_minecraft_gui_menu::lay_out_widget_screen;
use mcrs_minecraft_gui_menu::{CursorGrab, grab};
use mcrs_minecraft_gui_menu::{lays_out, spawned_without_menu};
use mcrs_minecraft_gui_options::OptionsScreen;
use mcrs_minecraft_gui_scene::{
    DebugChord, DebugChordPlugin, DebugChordSystems, GuiPhase, GuiPointerSystems,
};
use mcrs_minecraft_gui_screen::InventoryClickSystems;
use mcrs_minecraft_gui_screen::ScreenStack;
use mcrs_minecraft_gui_screen::close_top_screen;
use mcrs_minecraft_gui_screen::despawn_without_entry;
use mcrs_minecraft_protocol::{VarInt, WritePacket};
use mcrs_minecraft_protocol_field::player::PlayerAction;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundPlayerAction;
use mcrs_minecraft_widget_kernel::WidgetEvent;
use mcrs_voxel::BlockPos;

const FOCUS_LOSS_GRACE: Duration = Duration::from_millis(500);

pub struct PausePlugin;

#[derive(Resource, Default, PartialEq, Eq)]
struct FocusLossSince(Option<Duration>);

impl Plugin for PausePlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<DebugChordPlugin>() {
            app.add_plugins(DebugChordPlugin);
        }
        app.add_message::<WindowFocused>()
            .init_resource::<FocusLossSince>()
            .add_observer(despawn_without_entry::<PauseScreen>)
            .add_observer(despawn_without_entry::<PauseOverlay>)
            .add_systems(
                PreUpdate,
                (
                    (
                        lay_out_widget_screen::<PauseScreen>.run_if(lays_out::<PauseScreen>()),
                        lay_out_widget_screen::<PauseOverlay>.run_if(lays_out::<PauseOverlay>()),
                    )
                        .after(GuiPointerSystems)
                        .before(MenuInputSystems),
                    (follow_pause_screen, follow_pause_overlay)
                        .run_if(on_message::<MenuEvent>)
                        .after(MenuInputSystems)
                        .after(DebugChordSystems::Track),
                ),
            )
            .add_systems(
                PostUpdate,
                (
                    lay_out_widget_screen::<PauseScreen>
                        .run_if(spawned_without_menu::<PauseScreen>()),
                    lay_out_widget_screen::<PauseOverlay>
                        .run_if(spawned_without_menu::<PauseOverlay>()),
                )
                    .before(GuiPhase::Draw),
            )
            .add_systems(
                Update,
                track_focus_loss
                    .run_if(focus_or_options_changed)
                    .before(open_pause_screen),
            )
            .add_systems(
                Update,
                open_pause_screen
                    .run_if(
                        any_with_component::<LocalPlayer>.and_then(
                            input_just_pressed(KeyCode::Escape).or_else(focus_loss_armed),
                        ),
                    )
                    .after_ignore_deferred(close_top_screen)
                    .before_ignore_deferred(InventoryClickSystems)
                    .in_set(DebugChordSystems::Handle),
            );
    }
}

pub(crate) fn follow_pause_screen(
    mut events: MessageReader<MenuEvent>,
    mut screens: Query<&mut Menu, With<PauseScreen>>,
    mut buttons: ResMut<ButtonInput<MouseButton>>,
    mut cursor: Single<&mut CursorOptions, With<PrimaryWindow>>,
    mut leave: MessageWriter<LeaveRequest>,
    mut commands: Commands,
) {
    for event in events.read() {
        let Ok(mut menu) = screens.get_mut(event.screen) else {
            continue;
        };
        let MenuEventKind::Widget(WidgetEvent::Activated { widget, .. }) = event.kind else {
            if event.kind == MenuEventKind::CloseRequested {
                grab(&mut cursor, CursorGrab::Grabbed);
                buttons.reset_all();
            }
            continue;
        };
        match widget {
            pause_screen::BACK_TO_GAME => {
                commands.entity(event.screen).try_despawn();
                grab(&mut cursor, CursorGrab::Grabbed);
                buttons.reset_all();
            }
            pause_screen::OPTIONS => {
                commands.spawn(OptionsScreen);
            }
            pause_screen::LAST => {
                if let Some(last) = menu.widgets.get_mut(widget) {
                    last.active = false;
                }
                leave.write(LeaveRequest);
            }
            _ => {}
        }
    }
}

pub(crate) fn follow_pause_overlay(
    mut events: MessageReader<MenuEvent>,
    screens: Query<(), With<PauseOverlay>>,
    mut chord: DebugChord,
    mut buttons: ResMut<ButtonInput<MouseButton>>,
    mut cursor: Single<&mut CursorOptions, With<PrimaryWindow>>,
) {
    for event in events.read() {
        if event.kind != MenuEventKind::CloseRequested || !screens.contains(event.screen) {
            continue;
        }
        chord.claim();
        grab(&mut cursor, CursorGrab::Grabbed);
        buttons.reset_all();
    }
}

fn open_pause_screen(
    keys: Res<ButtonInput<KeyCode>>,
    stack: Res<ScreenStack>,
    mut chord: DebugChord,
    local_server: Option<Res<LocalServer>>,
    player: Query<&SyncedData, With<LocalPlayer>>,
    connection: Option<Single<PlayConnection, With<JoinedGame>>>,
    mut cursor: Single<&mut CursorOptions, With<PrimaryWindow>>,
    focus_loss: Res<FocusLossSince>,
    time: Res<Time<Real>>,
    mut commands: Commands,
) {
    if !stack.is_empty() {
        return;
    }
    if keys.just_pressed(KeyCode::Escape) {
        if chord.claim() && local_server.is_some() {
            commands.spawn(PauseOverlay);
        } else {
            commands.spawn(PauseScreen);
        }
    } else if focus_loss
        .0
        .is_some_and(|since| time.elapsed().saturating_sub(since) > FOCUS_LOSS_GRACE)
    {
        commands.spawn(PauseScreen);
    } else {
        return;
    }
    if player.iter().any(SyncedData::is_using_item)
        && let Some(mut connection) =
            connection.and_then(|connection| connection.into_inner().writer())
    {
        connection.write_packet(&ServerboundPlayerAction {
            action: PlayerAction::CancelUseItem,
            pos: BlockPos::new(0, 0, 0),
            direction: Direction::Down,
            sequence: VarInt(0),
        });
    }
    grab(&mut cursor, CursorGrab::Free);
}

#[cfg_attr(mcrs_lint, mcrs::event_condition)]
fn focus_or_options_changed(
    mut focused: MessageReader<WindowFocused>,
    options: Option<Res<ClientOptions>>,
    since: Res<FocusLossSince>,
) -> bool {
    let focused = focused.read().count() > 0;
    let options = options.is_some_and(|options| options.is_changed());
    focused || options || since.is_added()
}

fn track_focus_loss(
    window: Single<&Window, With<PrimaryWindow>>,
    options: Option<Res<ClientOptions>>,
    time: Res<Time<Real>>,
    mut since: ResMut<FocusLossSince>,
) {
    let armed = !window.focused
        && options
            .as_deref()
            .is_none_or(|options| options.pause_on_lost_focus);
    let next = armed.then(|| since.0.unwrap_or(time.elapsed()));
    since.set_if_neq(FocusLossSince(next));
}

fn focus_loss_armed(since: Res<FocusLossSince>) -> bool {
    since.0.is_some()
}

#[cfg(test)]
mod tests {
    mod jar {
        use bevy::input::keyboard::Key;
        use bevy::window::CursorGrabMode;
        use mcrs_minecraft_client_local_world::{LocalServer, LocalServerPhase, LocalWorldOrigin};
        use mcrs_minecraft_gui_geometry::GuiRect;
        use mcrs_minecraft_gui_scene::{DEBUG_MODIFIER, DebugModifier, GuiLayer};
        use mcrs_minecraft_gui_screen::ScreenStack;

        use super::super::*;
        use crate::in_world_test_app::{
            Stacked, add_backdrop, backdrop_quads, in_world_app, stacked,
        };
        use crate::pause_screen::{LAST, pause_screen};
        use mcrs_minecraft_gui_fixtures::gui_test_app::{
            caption, click, grab_mode, hold, release, shown_menu, tap_escape,
        };
        use mcrs_minecraft_gui_fixtures::gui_test_assets::{GUI, corpus_font, corpus_language};

        fn modifier_used(app: &mut App) -> bool {
            app.world_mut().resource_mut::<DebugModifier>().take_used()
        }

        #[test]
        fn the_chord_pauses_a_local_world_with_no_menu_and_opens_the_menu_elsewhere() {
            for (local, kind) in [(true, Stacked::PauseOverlay), (false, Stacked::Pause)] {
                let mut app = in_world_app();
                add_backdrop(&mut app);
                if local {
                    app.insert_resource(LocalServer {
                        phase: LocalServerPhase::Running,
                        origin: LocalWorldOrigin::Opened,
                    });
                }
                hold(&mut app, DEBUG_MODIFIER, Key::F3);
                hold(&mut app, KeyCode::Escape, Key::Escape);
                let top = app.world().resource::<ScreenStack>().top().unwrap();
                let drawn = app.world().get::<GuiLayer>(top).unwrap().quads();
                assert!(
                    shown_menu(app.world())
                        .unwrap()
                        .widgets
                        .iter()
                        .next()
                        .is_some()
                        && !drawn.is_empty(),
                    "the screen is laid out and drawn in the frame it opens, local {local}"
                );
                release(&mut app, KeyCode::Escape, Key::Escape);
                assert_eq!(stacked(&app), [kind], "local {local}");
                assert!(modifier_used(&mut app), "local {local}");
                let backdrop = backdrop_quads(&mut app);
                if !local {
                    assert!(!backdrop.is_empty(), "the pause menu draws its background");
                    continue;
                }
                assert!(backdrop.is_empty(), "the overlay leaves the world visible");
                let menu = shown_menu(app.world()).unwrap();
                let placed: Vec<(&str, GuiRect)> = menu
                    .widgets
                    .iter()
                    .map(|widget| (widget.caption.as_str(), widget.rect()))
                    .collect();
                assert_eq!(placed, [("Game Paused", GuiRect::new(181, 10, 64, 9))]);
                assert_eq!(grab_mode(&mut app), CursorGrabMode::None);

                tap_escape(&mut app);
                assert!(stacked(&app).is_empty());
                assert!(modifier_used(&mut app));
                assert_eq!(grab_mode(&mut app), CursorGrabMode::Locked);
            }
        }

        #[test]
        fn the_last_button_of_a_local_world_leaves_the_session() {
            let mut app = in_world_app();
            app.insert_resource(LocalServer {
                phase: LocalServerPhase::Running,
                origin: LocalWorldOrigin::Opened,
            });
            tap_escape(&mut app);
            assert_eq!(caption(&app, LAST), "Save and Quit to Title");
            click(&mut app, 150, 135);
            assert_eq!(app.should_exit(), None);
            assert!(!app.world().resource::<Messages<LeaveRequest>>().is_empty());
            let menu = shown_menu(app.world()).unwrap();
            assert!(!menu.widgets.get(LAST).unwrap().active);
        }

        #[test]
        fn the_pause_screen_places_its_widgets() {
            let pause =
                pause_screen(GUI, corpus_language(), corpus_font(), "menu.returnToMenu").unwrap();
            let placed: Vec<(String, GuiRect)> = pause
                .iter()
                .map(|widget| (widget.caption.clone(), widget.rect()))
                .collect();
            let expected = [
                ("Game Menu", GuiRect::new(187, 40, 52, 9)),
                ("Back to Game", GuiRect::new(111, 80, 204, 20)),
                ("Options...", GuiRect::new(111, 104, 98, 20)),
                ("Save and Quit to Title", GuiRect::new(111, 128, 204, 20)),
            ]
            .map(|(caption, rect)| (caption.to_owned(), rect));
            assert_eq!(placed, expected);
        }
    }
}
