use std::time::Duration;

use bevy::ecs::system::{SystemParam, SystemParamItem};
use bevy::prelude::*;
use bevy::time::Real;
use bevy::window::{CursorOptions, PrimaryWindow};
use mcrs_minecraft_client_column_cache::CameraSectionReady;
use mcrs_minecraft_client_connection::{ConnectionEnd, ConnectionEnded};
use mcrs_minecraft_client_local_world::{
    LocalServer, LocalServerError, LocalServerPhase, LocalServerStopped, LocalWorldOrigin,
    WorldStoreError,
};
use mcrs_minecraft_client_session::{JoinedGame, LevelChunksLoadStarted};
use mcrs_minecraft_client_widget::Widget;
use mcrs_minecraft_gui_geometry::GuiExtent;

use crate::disconnected_screen::{DisconnectedScreen, disconnected_screen};
use crate::level_loading_screen::LevelLoadingScreen;
use crate::message_screen::{MessageScreen, ScreenMessage, spawn_message_screen};
use crate::title_screen::TitleScreen;
use mcrs_minecraft_font::{ClientLanguage, Font, Span};
use mcrs_minecraft_gui_menu::WidgetScreen;
use mcrs_minecraft_gui_menu::{CursorGrab, grab};
use mcrs_minecraft_gui_scene::WHITE;
use mcrs_minecraft_gui_screen::{ScreenEntry, ScreenStack, TopScreen};

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorldScreen {
    List,
    Dialog,
}

const LOADING_TIMEOUT: Duration = Duration::from_secs(30);
const CREATED_WORLD_DELAY: Duration = Duration::from_millis(500);

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SessionSystems;

#[derive(Resource, Default)]
pub struct DisconnectReason(pub Option<Reason>);

#[derive(Clone, Debug)]
pub enum Reason {
    Connection(ConnectionEnd),
    LocalServer(LocalServerError),
    WorldStore(WorldStoreError),
}

impl Reason {
    pub(crate) fn title_key(&self) -> &'static str {
        match self {
            Self::Connection(ConnectionEnd::JoinFailed(_)) => "connect.failed",
            Self::Connection(_) => "disconnect.lost",
            Self::LocalServer(_) | Self::WorldStore(_) => "selectWorld.access_failure",
        }
    }

    pub(crate) fn text(&self, language: &ClientLanguage) -> String {
        match self {
            Self::Connection(ConnectionEnd::Kicked(text)) => language.plain_text(text),
            Self::Connection(ConnectionEnd::JoinFailed(cause)) => language.plain_text(cause),
            Self::Connection(ConnectionEnd::Lost(cause)) => cause.clone(),
            Self::Connection(ConnectionEnd::PacketError { .. }) => {
                language.get("disconnect.packetError").to_owned()
            }
            Self::Connection(end) => end.to_string(),
            Self::LocalServer(LocalServerError::Held) | Self::WorldStore(WorldStoreError::Held) => {
                language.get("selectWorld.locked").to_owned()
            }
            Self::LocalServer(error) => error.to_string(),
            Self::WorldStore(error) => error.to_string(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SessionScreen {
    NoWorldScreen,
    WorldList,
    OtherWorldScreen,
    Message(ScreenMessage),
    LevelLoading,
    Disconnected,
}

const NO_SCREEN: SessionScreen = SessionScreen::NoWorldScreen;

#[derive(Default)]
pub(crate) struct LoadingTimes {
    joined_at: Option<Duration>,
    ready_at: Option<Duration>,
}

#[derive(SystemParam)]
pub(crate) struct SessionState<'w, 's> {
    local: Option<Res<'w, LocalServer>>,
    joined: Query<'w, 's, Has<LevelChunksLoadStarted>, With<JoinedGame>>,
    camera_ready: Option<Res<'w, CameraSectionReady>>,
    ended: MessageReader<'w, 's, ConnectionEnded>,
    stopped: MessageReader<'w, 's, LocalServerStopped>,
    stack: Res<'w, ScreenStack>,
    titles: Query<'w, 's, (), With<TitleScreen>>,
    level_loading: Query<'w, 's, (), With<LevelLoadingScreen>>,
    disconnected: Query<'w, 's, (), With<DisconnectedScreen>>,
    messages: Query<'w, 's, &'static MessageScreen>,
    world_screens: Query<'w, 's, &'static WorldScreen>,
    time: Res<'w, Time<Real>>,
}

fn shown_screen(session: &SessionState) -> SessionScreen {
    if !session.level_loading.is_empty() {
        SessionScreen::LevelLoading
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
        NO_SCREEN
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
    let left = ended_screen(&mut session, &mut reason)
        .or_else(|| stopped_screen(&mut session, &mut reason));
    let Some(next) = left.or_else(|| entry_screen(shown, &session, &mut loading)) else {
        return;
    };
    if next != SessionScreen::LevelLoading {
        *loading = LoadingTimes::default();
    }
    if next == NO_SCREEN {
        for stacked in session.stack.iter() {
            commands
                .entity(stacked)
                .try_remove::<(ScreenEntry, TopScreen)>();
        }
    }
    if let Some(mut cursor) = cursor {
        if left.is_none() && next == NO_SCREEN {
            grab(&mut cursor, CursorGrab::Grabbed);
        } else if shown == NO_SCREEN && session.stack.is_empty() {
            grab(&mut cursor, CursorGrab::Free);
        }
    }
    if next == shown {
        return;
    }
    match next {
        SessionScreen::Message(message) => {
            spawn_message_screen(commands.reborrow(), message);
        }
        SessionScreen::LevelLoading => {
            commands.spawn(LevelLoadingScreen);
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
        if !matches!(ended.reason, ConnectionEnd::Left) && reason.0.is_none() {
            reason.0 = Some(Reason::Connection(ended.reason.clone()));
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
        NO_SCREEN
    }
}

fn entry_screen(
    shown: SessionScreen,
    session: &SessionState,
    loading: &mut LoadingTimes,
) -> Option<SessionScreen> {
    let local = session.local.as_deref();
    match shown {
        SessionScreen::WorldList => entered_screen(session, loading),
        SessionScreen::NoWorldScreen if !session.titles.is_empty() => {
            entered_screen(session, loading)
        }
        SessionScreen::Message(
            ScreenMessage::ReadingWorldData | ScreenMessage::PreparingWorldCreation,
        ) => local
            .is_some_and(|local| local.phase == LocalServerPhase::Running)
            .then_some(SessionScreen::LevelLoading),
        SessionScreen::LevelLoading => level_loading_closes(session, loading).then_some(NO_SCREEN),
        _ => None,
    }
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
    let Some(chunks_started) = session.joined.iter().next() else {
        *loading = LoadingTimes::default();
        return false;
    };
    let joined_at = *loading.joined_at.get_or_insert(now);
    let camera_ready = session.camera_ready.as_deref().is_some_and(|ready| ready.0)
        || now.saturating_sub(joined_at) >= LOADING_TIMEOUT;
    if !(chunks_started && camera_ready) {
        return false;
    }
    let ready_at = *loading.ready_at.get_or_insert(now);
    let delay = match session.local.as_deref().map(|local| local.origin) {
        Some(LocalWorldOrigin::Created) => CREATED_WORLD_DELAY,
        Some(LocalWorldOrigin::Opened) | None => Duration::ZERO,
    };
    now.saturating_sub(ready_at) >= delay
}

impl WidgetScreen for DisconnectedScreen {
    type Source = Res<'static, DisconnectReason>;

    fn build_widgets(
        &self,
        extent: GuiExtent,
        language: &ClientLanguage,
        font: &Font,
        source: &SystemParamItem<'_, '_, Self::Source>,
    ) -> Option<impl IntoIterator<Item = Widget>> {
        let title_key = source
            .0
            .as_ref()
            .map_or("disconnect.lost", Reason::title_key);
        let spans: Vec<Span> = source
            .0
            .iter()
            .map(|reason| Span::new(reason.text(language), WHITE))
            .collect();
        disconnected_screen(extent, language, font, title_key, &spans)
    }
}

#[cfg(test)]
mod tests {
    mod jar {
        use bevy::window::CursorGrabMode;
        use mcrs_minecraft_client_session::Player;
        use mcrs_minecraft_gui_geometry::GuiRect;
        use mcrs_minecraft_widget_kernel::WidgetId;

        use super::super::*;
        use crate::disconnected_screen::{self, disconnected_screen};
        use crate::level_loading_screen::level_loading_screen;
        use crate::message_screen;
        use crate::session_test_app::{Stacked, session_app, stacked, top};
        use mcrs_minecraft_font::Span;
        use mcrs_minecraft_gui_primitives::gui_test_app::{advance, caption, click, grab_mode};
        use mcrs_minecraft_gui_primitives::gui_test_assets::GUI;
        use mcrs_minecraft_gui_primitives::gui_test_assets::corpus_font;
        use mcrs_minecraft_gui_primitives::gui_test_assets::corpus_language;
        use mcrs_minecraft_gui_scene::WHITE;
        use mcrs_minecraft_gui_screen::WorldShown;
        use mcrs_minecraft_text::Text;

        fn join(app: &mut App) -> Entity {
            app.world_mut().spawn(Player);
            app.world_mut()
                .spawn((
                    JoinedGame {
                        player_id: 0,
                        dimensions: Vec::new(),
                    },
                    LevelChunksLoadStarted,
                ))
                .id()
        }

        fn end(app: &mut App, session: Entity, reason: ConnectionEnd) {
            app.world_mut().despawn(session);
            let players: Vec<Entity> = app
                .world_mut()
                .query_filtered::<Entity, With<Player>>()
                .iter(app.world())
                .collect();
            for player in players {
                app.world_mut().despawn(player);
            }
            app.world_mut().write_message(ConnectionEnded { reason });
            app.update();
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
                ConnectionEnd::JoinFailed(Text::text("Connection refused")),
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

        #[test]
        fn the_screens_follow_the_session_into_a_world_and_out_of_it() {
            let mut app = session_app();
            let player = app
                .world_mut()
                .query_filtered::<Entity, With<Player>>()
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

        #[test]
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

        #[test]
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

        #[test]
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

        #[test]
        fn the_session_screens_sit_where_their_rules_place_them() {
            let language = corpus_language();
            let font = corpus_font();
            let saving = language.get(message_screen::message_key(ScreenMessage::SavingWorld));
            let message = message_screen::message_box(GUI, font.str_width(saving));
            let loading = level_loading_screen(GUI, language, font);
            let disconnected = disconnected_screen(
                GUI,
                language,
                font,
                "disconnect.lost",
                &[Span::new("Timed out", WHITE)],
            )
            .unwrap();
            let placed: Vec<(&str, GuiRect)> = [
                ("Saving world", message.rect),
                (
                    "Saving world",
                    GuiRect::new(message.text.x, message.text.y, font.str_width(saving), 9),
                ),
            ]
            .into_iter()
            .chain(
                std::iter::once(&loading)
                    .chain(&disconnected)
                    .map(|widget| (widget.caption.as_str(), widget.rect())),
            )
            .collect();
            let [title, reason, back] = &placed[3..] else {
                panic!("three widgets");
            };
            assert_eq!(
                placed[..3],
                [
                    ("Saving world", GuiRect::new(170, 116, 87, 33)),
                    ("Saving world", GuiRect::new(182, 128, 63, 9)),
                    ("Loading terrain...", GuiRect::new(171, 70, 84, 9)),
                ]
            );
            assert_eq!((title.0, title.1.y), ("Connection Lost", 89));
            assert_eq!((reason.0, reason.1.y), ("Timed out", 118));
            assert_eq!(
                *back,
                ("Back to Title Screen", GuiRect::new(113, 139, 200, 20))
            );
        }
    }
}
