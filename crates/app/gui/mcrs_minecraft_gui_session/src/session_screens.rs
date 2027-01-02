use std::time::Duration;

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::time::Real;
use bevy::window::{CursorOptions, PrimaryWindow};
use mcrs_minecraft_client_column_cache::CameraSectionReady;
use mcrs_minecraft_client_connection::{ConnectionEnd, ConnectionEnded};
use mcrs_minecraft_client_local_world::{
    LocalServer, LocalServerPhase, LocalServerStopped, LocalWorldOrigin,
};
use mcrs_minecraft_client_session::{
    InSession, JoinedGame, LevelChunksLoad, LocalPlayer, entered_configuration,
};

use crate::disconnected_screen::{DisconnectReason, DisconnectedScreen, Reason};
use crate::level_loading_screen::LevelLoadingScreen;
use crate::message_screen::{MessageScreen, ScreenMessage, spawn_message_screen};
use crate::reconfiguring_screen::ReconfiguringScreen;
use crate::title_screen::TitleScreen;
use mcrs_minecraft_gui_menu::{CursorGrab, grab};
use mcrs_minecraft_gui_screen::{ScreenEntry, ScreenStack, TopScreen};
use mcrs_minecraft_protocol::ConnectionState;

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorldScreen {
    List,
    Dialog,
}

const LOADING_TIMEOUT: Duration = Duration::from_secs(30);
const CREATED_WORLD_DELAY: Duration = Duration::from_millis(500);

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SessionSystems;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SessionScreen {
    NoWorldScreen,
    WorldList,
    OtherWorldScreen,
    Message(ScreenMessage),
    LevelLoading,
    Reconfiguring,
    Disconnected,
}

#[derive(Default)]
pub(crate) struct LoadingTimes {
    joined_at: Option<Duration>,
    ready_at: Option<Duration>,
}

#[derive(SystemParam)]
pub(crate) struct SessionState<'w, 's> {
    local: Option<Res<'w, LocalServer>>,
    joined: Query<'w, 's, &'static LevelChunksLoad, With<JoinedGame>>,
    connections: Query<'w, 's, &'static ConnectionState, Changed<ConnectionState>>,
    players: Query<'w, 's, &'static InSession, With<LocalPlayer>>,
    camera_ready: Option<Res<'w, CameraSectionReady>>,
    ended: MessageReader<'w, 's, ConnectionEnded>,
    stopped: MessageReader<'w, 's, LocalServerStopped>,
    stack: Res<'w, ScreenStack>,
    titles: Query<'w, 's, (), With<TitleScreen>>,
    level_loading: Query<'w, 's, (), With<LevelLoadingScreen>>,
    reconfiguring: Query<'w, 's, (), With<ReconfiguringScreen>>,
    disconnected: Query<'w, 's, (), With<DisconnectedScreen>>,
    messages: Query<'w, 's, &'static MessageScreen>,
    world_screens: Query<'w, 's, &'static WorldScreen>,
    time: Res<'w, Time<Real>>,
}

fn shown_screen(session: &SessionState) -> SessionScreen {
    if !session.level_loading.is_empty() {
        SessionScreen::LevelLoading
    } else if !session.reconfiguring.is_empty() {
        SessionScreen::Reconfiguring
    } else if !session.disconnected.is_empty() {
        SessionScreen::Disconnected
    } else if let Ok(MessageScreen(message)) = session.messages.single() {
        SessionScreen::Message(*message)
    } else if session
        .world_screens
        .iter()
        .any(|screen| *screen == WorldScreen::List)
    {
        SessionScreen::WorldList
    } else if !session.world_screens.is_empty() {
        SessionScreen::OtherWorldScreen
    } else {
        SessionScreen::NoWorldScreen
    }
}

pub(crate) fn follow_session(
    mut session: SessionState,
    mut reason: ResMut<DisconnectReason>,
    cursor: Option<Single<&mut CursorOptions, With<PrimaryWindow>>>,
    mut loading: Local<LoadingTimes>,
    mut commands: Commands,
) {
    let shown = shown_screen(&session);
    if !matches!(
        shown,
        SessionScreen::Disconnected | SessionScreen::Message(ScreenMessage::SavingWorld)
    ) {
        reason.0 = None;
    }
    let left = ended_screen(shown, &mut session, &mut reason)
        .or_else(|| stopped_screen(&mut session, &mut reason));
    let Some(next) = left.or_else(|| entry_screen(shown, &session, &mut loading)) else {
        return;
    };
    if next != SessionScreen::LevelLoading {
        *loading = LoadingTimes::default();
    }
    if next == SessionScreen::NoWorldScreen {
        for stacked in session.stack.iter() {
            commands
                .entity(stacked)
                .try_remove::<(ScreenEntry, TopScreen)>();
        }
    }
    if let Some(mut cursor) = cursor {
        if left.is_none() && next == SessionScreen::NoWorldScreen {
            grab(&mut cursor, CursorGrab::Grabbed);
        } else if shown == SessionScreen::NoWorldScreen && session.stack.is_empty() {
            grab(&mut cursor, CursorGrab::Free);
        }
    }
    if next == shown && next != SessionScreen::Reconfiguring {
        return;
    }
    match next {
        SessionScreen::Message(message) => {
            spawn_message_screen(commands.reborrow(), message);
        }
        SessionScreen::LevelLoading => {
            commands.spawn(LevelLoadingScreen);
        }
        SessionScreen::Reconfiguring => {
            commands.spawn(ReconfiguringScreen::default());
        }
        SessionScreen::Disconnected => {
            commands.spawn(DisconnectedScreen);
        }
        SessionScreen::NoWorldScreen
        | SessionScreen::WorldList
        | SessionScreen::OtherWorldScreen => {}
    }
}

fn ended_screen(
    shown: SessionScreen,
    session: &mut SessionState,
    reason: &mut DisconnectReason,
) -> Option<SessionScreen> {
    let mut next = None;
    let starting = session
        .local
        .as_deref()
        .is_some_and(|local| local.phase == LocalServerPhase::Starting);
    for ended in session.ended.read() {
        if starting {
            continue;
        }
        if reason.0.is_none() {
            reason.0 = match (&ended.reason, shown) {
                (ConnectionEnd::Left, SessionScreen::Reconfiguring) => Some(Reason::Aborted),
                (ConnectionEnd::Left, _) => None,
                (end, _) => Some(Reason::Connection(end.clone())),
            };
        }
        next = Some(if session.local.is_some() {
            SessionScreen::Message(ScreenMessage::SavingWorld)
        } else {
            after_session(reason)
        });
    }
    next
}

fn stopped_screen(
    session: &mut SessionState,
    reason: &mut DisconnectReason,
) -> Option<SessionScreen> {
    let joined = !session.joined.is_empty();
    let mut next = None;
    for LocalServerStopped(result) in session.stopped.read() {
        if joined {
            continue;
        }
        if let Err(error) = result
            && reason.0.is_none()
        {
            reason.0 = Some(Reason::LocalServer(error.clone()));
        }
        next = Some(after_session(reason));
    }
    next
}

fn after_session(reason: &DisconnectReason) -> SessionScreen {
    if reason.0.is_some() {
        SessionScreen::Disconnected
    } else {
        SessionScreen::NoWorldScreen
    }
}

fn entry_screen(
    shown: SessionScreen,
    session: &SessionState,
    loading: &mut LoadingTimes,
) -> Option<SessionScreen> {
    let local = session.local.as_deref();
    match shown {
        SessionScreen::NoWorldScreen | SessionScreen::LevelLoading if reconfigures(session) => {
            Some(SessionScreen::Reconfiguring)
        }
        SessionScreen::Reconfiguring if entered_configuration(session.connections) => {
            Some(SessionScreen::Reconfiguring)
        }
        SessionScreen::Reconfiguring => {
            (!session.joined.is_empty()).then_some(SessionScreen::LevelLoading)
        }
        SessionScreen::WorldList => entered_screen(session, loading),
        SessionScreen::NoWorldScreen if !session.titles.is_empty() => {
            entered_screen(session, loading)
        }
        SessionScreen::Message(
            ScreenMessage::ReadingWorldData | ScreenMessage::PreparingWorldCreation,
        ) => local
            .is_some_and(|local| local.phase == LocalServerPhase::Running)
            .then_some(SessionScreen::LevelLoading),
        SessionScreen::LevelLoading => {
            level_loading_closes(session, loading).then_some(SessionScreen::NoWorldScreen)
        }
        _ => None,
    }
}

fn reconfigures(session: &SessionState) -> bool {
    session
        .players
        .iter()
        .any(|InSession(connection)| !session.joined.contains(*connection))
}

fn entered_screen(session: &SessionState, loading: &mut LoadingTimes) -> Option<SessionScreen> {
    match session.local.as_deref() {
        Some(local) if local.phase != LocalServerPhase::Stopping => {
            Some(SessionScreen::Message(match local.origin {
                LocalWorldOrigin::Opened => ScreenMessage::ReadingWorldData,
                LocalWorldOrigin::Created => ScreenMessage::PreparingWorldCreation,
            }))
        }
        None if !session.joined.is_empty() => {
            loading.joined_at = Some(session.time.elapsed());
            Some(SessionScreen::LevelLoading)
        }
        _ => None,
    }
}

fn level_loading_closes(session: &SessionState, loading: &mut LoadingTimes) -> bool {
    let now = session.time.elapsed();
    let Some(chunks) = session.joined.iter().next() else {
        *loading = LoadingTimes::default();
        return false;
    };
    let joined_at = *loading.joined_at.get_or_insert(now);
    let camera_ready = session.camera_ready.as_deref().is_some_and(|ready| ready.0)
        || now.saturating_sub(joined_at) >= LOADING_TIMEOUT;
    if !(*chunks == LevelChunksLoad::Started && camera_ready) {
        return false;
    }
    let ready_at = *loading.ready_at.get_or_insert(now);
    let delay = match session.local.as_deref().map(|local| local.origin) {
        Some(LocalWorldOrigin::Created) => CREATED_WORLD_DELAY,
        Some(LocalWorldOrigin::Opened) | None => Duration::ZERO,
    };
    now.saturating_sub(ready_at) >= delay
}

#[cfg(test)]
mod tests {
    mod jar {
        use bevy::input::keyboard::Key;
        use bevy::window::CursorGrabMode;
        use mcrs_minecraft_client_connection::LeaveRequest;
        use mcrs_minecraft_client_local_world::LocalServerError;
        use mcrs_minecraft_widget_kernel::WidgetId;

        use super::super::*;
        use crate::disconnected_screen;
        use crate::session_test_app::{Stacked, session_app, stacked, top};
        use mcrs_minecraft_engine_packet_events::Received;
        use mcrs_minecraft_gui_fixtures::gui_test_app::{
            advance, caption, click, drained, grab_mode, press, shown_menu,
        };
        use mcrs_minecraft_gui_scene::GuiSize;
        use mcrs_minecraft_gui_screen::WorldShown;
        use mcrs_minecraft_protocol::configuration::ClientboundCodeOfConduct;
        use mcrs_minecraft_text::Text;

        fn join(app: &mut App) -> Entity {
            app.world_mut().spawn(LocalPlayer);
            app.world_mut()
                .spawn((
                    JoinedGame {
                        player_id: 0,
                        dimensions: Vec::new(),
                    },
                    LevelChunksLoad::Started,
                ))
                .id()
        }

        fn end(app: &mut App, session: Entity, reason: ConnectionEnd) {
            app.world_mut().despawn(session);
            let players: Vec<Entity> = app
                .world_mut()
                .query_filtered::<Entity, With<LocalPlayer>>()
                .iter(app.world())
                .collect();
            for player in players {
                app.world_mut().despawn(player);
            }
            app.world_mut().write_message(ConnectionEnded { reason });
            app.update();
        }

        #[test]
        fn a_code_of_conduct_ends_the_join_with_its_reason() {
            let mut app = session_app();
            let session = app.world_mut().spawn_empty().id();
            app.world_mut()
                .trigger(Received::<ClientboundCodeOfConduct>::new(
                    session,
                    vec![0].into(),
                ));
            app.update();
            assert_eq!(stacked(&app), [Stacked::Disconnected]);
            assert_eq!(
                caption(&app, disconnected_screen::TITLE),
                "Failed to connect to the server"
            );
        }

        fn assert_disconnect_screens(app: &mut App) {
            let shown = |app: &App| {
                (
                    stacked(app),
                    caption(app, disconnected_screen::TITLE),
                    caption(app, disconnected_screen::REASON),
                )
            };
            let disconnected = |title: &str, reason: &str| {
                (
                    vec![Stacked::Disconnected],
                    title.to_owned(),
                    reason.to_owned(),
                )
            };
            assert_eq!(shown(app), disconnected("Connection Lost", "Timed out"));
            click(app, 150, 145);
            assert_eq!(stacked(app), [Stacked::Title]);

            app.world_mut()
                .write_message(LocalServerStopped(Err(LocalServerError::Held)));
            app.update();
            let locked = disconnected(
                "Failed to access world",
                "Locked by another running instance of Minecraft.",
            );
            assert_eq!(shown(app), locked);
            let late = app.world_mut().spawn_empty().id();
            end(app, late, ConnectionEnd::Lost("Timed out".to_owned()));
            assert_eq!(shown(app), locked, "the screen keeps its reason");
            click(app, 150, 145);

            let session = app.world_mut().spawn_empty().id();
            end(
                app,
                session,
                ConnectionEnd::JoinFailed(Text::plain("Connection refused")),
            );
            assert_eq!(
                shown(app),
                disconnected("Failed to connect to the server", "Connection refused")
            );
            click(app, 150, 145);

            let session = app.world_mut().spawn_empty().id();
            let invalid_session =
                Text::translate("disconnect.loginFailedInfo.invalidSession", Vec::new());
            end(
                app,
                session,
                ConnectionEnd::JoinFailed(Text::translate(
                    "disconnect.loginFailedInfo",
                    [invalid_session],
                )),
            );
            let (_, _, reason) = shown(app);
            assert!(reason.starts_with("Failed to log in: "), "{reason}");
            assert!(!reason.contains("loginFailedInfo"), "{reason}");
        }

        fn the_screens_follow_the_session_into_a_world_and_out_of_it() {
            let mut app = session_app();
            let player = app
                .world_mut()
                .query_filtered::<Entity, With<LocalPlayer>>()
                .single(app.world())
                .unwrap();
            app.world_mut().despawn(player);
            app.insert_resource(WorldShown::Hidden);
            app.insert_resource(CameraSectionReady(false));
            advance(&mut app, 0);
            assert_eq!(stacked(&app), [Stacked::Title]);

            app.insert_resource(LocalServer {
                phase: LocalServerPhase::Starting,
                origin: LocalWorldOrigin::Created,
            });
            app.update();
            let preparing = Stacked::Message(ScreenMessage::PreparingWorldCreation);
            assert_eq!(top(&app), preparing);
            app.world_mut()
                .resource_mut::<LocalServer>()
                .map_unchanged(|resource| &mut resource.phase)
                .set_if_neq(LocalServerPhase::Running);
            app.update();
            assert_eq!(stacked(&app), [Stacked::LevelLoading]);
            assert_eq!(caption(&app, WidgetId(0)), "Loading terrain...");
            let session = join(&mut app);
            advance(&mut app, 10_000);
            assert_eq!(stacked(&app), [Stacked::LevelLoading]);
            app.insert_resource(CameraSectionReady(true));
            advance(&mut app, 0);
            advance(&mut app, 499);
            assert_eq!(stacked(&app), [Stacked::LevelLoading]);
            advance(&mut app, 1);
            assert!(stacked(&app).is_empty());
            assert_eq!(grab_mode(&mut app), CursorGrabMode::Locked);

            end(&mut app, session, ConnectionEnd::Left);
            assert_eq!(top(&app), Stacked::Message(ScreenMessage::SavingWorld));
            assert_eq!(grab_mode(&mut app), CursorGrabMode::None);
            app.world_mut().remove_resource::<LocalServer>();
            app.world_mut().write_message(LocalServerStopped(Ok(())));
            app.update();
            assert_eq!(stacked(&app), [Stacked::Title]);

            app.insert_resource(CameraSectionReady(false));
            let session = join(&mut app);
            app.update();
            assert_eq!(stacked(&app), [Stacked::LevelLoading]);
            advance(&mut app, 29_999);
            assert_eq!(stacked(&app), [Stacked::LevelLoading]);
            advance(&mut app, 1);
            assert!(stacked(&app).is_empty());
            end(
                &mut app,
                session,
                ConnectionEnd::Lost("Timed out".to_owned()),
            );
            assert_disconnect_screens(&mut app);
        }

        fn a_local_server_that_stops_during_play_leaves_the_end_of_the_connection_to_decide() {
            let mut app = session_app();
            let session = join(&mut app);
            app.world_mut()
                .write_message(LocalServerStopped(Err(LocalServerError::Panicked)));
            app.update();
            assert!(stacked(&app).is_empty());
            end(
                &mut app,
                session,
                ConnectionEnd::Lost("Connection closed".to_owned()),
            );
            assert_eq!(stacked(&app), [Stacked::Disconnected]);
            assert_eq!(caption(&app, disconnected_screen::TITLE), "Connection Lost");
            assert_eq!(
                caption(&app, disconnected_screen::REASON),
                "Connection closed"
            );
        }

        fn a_packet_error_shows_the_protocol_error_reason() {
            let mut app = session_app();
            let session = join(&mut app);
            app.update();
            end(
                &mut app,
                session,
                ConnectionEnd::PacketError {
                    packet: "level_chunk_with_light",
                    cause: "bad column".to_owned(),
                },
            );
            assert_eq!(stacked(&app), [Stacked::Disconnected]);
            assert_eq!(caption(&app, disconnected_screen::TITLE), "Connection Lost");
            assert_eq!(
                caption(&app, disconnected_screen::REASON),
                "Network Protocol Error"
            );
        }

        fn leaving_a_remote_world_closes_its_screens_and_shows_the_title() {
            let mut app = session_app();
            let session = join(&mut app);
            app.update();
            app.world_mut().spawn(ScreenEntry::default());
            app.update();
            assert_eq!(stacked(&app), [Stacked::Other]);
            end(&mut app, session, ConnectionEnd::Left);
            app.update();
            assert_eq!(stacked(&app), [Stacked::Title]);
        }

        fn a_reconfiguration_shows_its_own_screen_until_the_next_join() {
            for open_screens in [0, 2] {
                let mut app = session_app();
                let session = join(&mut app);
                let players: Vec<Entity> = app
                    .world_mut()
                    .query_filtered::<Entity, With<LocalPlayer>>()
                    .iter(app.world())
                    .collect();
                for player in players {
                    app.world_mut()
                        .entity_mut(player)
                        .insert(InSession(session));
                }
                app.insert_resource(CameraSectionReady(true));
                app.update();
                for _ in 0..open_screens {
                    app.world_mut().spawn(ScreenEntry::default());
                }
                app.update();
                assert_eq!(stacked(&app), vec![Stacked::Other; open_screens]);

                let joined = app
                    .world_mut()
                    .entity_mut(session)
                    .take::<JoinedGame>()
                    .unwrap();
                app.world_mut()
                    .entity_mut(session)
                    .remove::<LevelChunksLoad>();
                app.update();
                assert_eq!(stacked(&app), [Stacked::Reconfiguring]);
                assert_eq!(caption(&app, WidgetId(0)), "Reconfiguring...");
                assert_eq!(grab_mode(&mut app), CursorGrabMode::None);

                app.world_mut()
                    .entity_mut(session)
                    .insert((joined, LevelChunksLoad::Awaited));
                app.update();
                assert_eq!(stacked(&app), [Stacked::LevelLoading]);
                app.world_mut()
                    .entity_mut(session)
                    .insert(LevelChunksLoad::Started);
                advance(&mut app, 0);
                assert!(stacked(&app).is_empty());
                assert_eq!(grab_mode(&mut app), CursorGrabMode::Locked);
            }
        }

        fn the_reconfiguration_ends_with_its_button_after_600_ticks() {
            let mut app = session_app();
            let session = app.world_mut().spawn_empty().id();
            app.world_mut().spawn((LocalPlayer, InSession(session)));
            app.world_mut().spawn(ScreenEntry::default());
            app.update();
            app.update();
            assert_eq!(stacked(&app), [Stacked::Reconfiguring]);

            let requests_of_a_click = |app: &mut App| {
                let size = *app.world().resource::<GuiSize>();
                click(app, size.width / 2, size.height / 2 + 14);
                drained::<LeaveRequest>(app).len()
            };
            for _ in 0..599 {
                app.world_mut().run_schedule(FixedUpdate);
            }
            app.world_mut()
                .entity_mut(session)
                .insert(ConnectionState::Configuration);
            app.update();
            app.update();
            assert_eq!(stacked(&app), [Stacked::Reconfiguring]);
            for _ in 0..599 {
                app.world_mut().run_schedule(FixedUpdate);
            }
            assert_eq!(
                requests_of_a_click(&mut app),
                0,
                "a second configuration starts the count of the button again"
            );

            press(&mut app, KeyCode::Tab, Key::Tab, None);
            app.world_mut().run_schedule(FixedUpdate);
            let mut size = app.world_mut().resource_mut::<GuiSize>();
            let taller = GuiSize {
                height: size.height + 100,
                ..*size
            };
            size.set_if_neq(taller);
            app.update();
            let menu = shown_menu(app.world()).unwrap();
            assert_eq!(
                menu.widgets.focused(),
                None,
                "a resize gives no widget the focus"
            );
            assert_eq!(requests_of_a_click(&mut app), 1);

            end(&mut app, session, ConnectionEnd::Left);
            assert_eq!(stacked(&app), [Stacked::Disconnected]);
            assert_eq!(caption(&app, disconnected_screen::TITLE), "Connection Lost");
            assert_eq!(caption(&app, disconnected_screen::REASON), "Aborted");
        }

        #[test]
        fn the_session_screens_follow_the_session_and_the_title_screen_fades_and_takes_clicks() {
            the_screens_follow_the_session_into_a_world_and_out_of_it();
            a_local_server_that_stops_during_play_leaves_the_end_of_the_connection_to_decide();
            a_packet_error_shows_the_protocol_error_reason();
            leaving_a_remote_world_closes_its_screens_and_shows_the_title();
            a_reconfiguration_shows_its_own_screen_until_the_next_join();
            the_reconfiguration_ends_with_its_button_after_600_ticks();
            crate::title_draw::tests::jar::only_the_first_title_screen_of_a_run_fades_in_once_its_assets_load();
            crate::title_plugin::tests::a_click_in_a_resize_frame_hits_the_new_layout();
        }
    }
}
