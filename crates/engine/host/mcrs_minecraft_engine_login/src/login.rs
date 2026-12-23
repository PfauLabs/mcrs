use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::lifecycle::Insert;
use bevy_ecs::prelude::{On, Query};
use bevy_ecs::query::{Has, With, Without};
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::common_conditions::any_with_component;
use bevy_ecs::schedule::common_conditions::resource_exists;
use bevy_ecs::system::{Commands, Res, ResMut};
use bevy_ecs::world::EntityWorldMut;
use mcrs_minecraft_engine_connection::{
    ConnectionBuffers, NetworkSet, PreGamePass, ServerSideConnection, TickWake, add_pre_game_pass,
};
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_network::Peer;
use mcrs_minecraft_network_server::{
    ForwardedIdentity, Forwarding, ForwardingRefusal, forwarding_query,
};
use mcrs_minecraft_protocol::ConnectionState;
use mcrs_minecraft_protocol::login::{
    ServerboundCustomQueryAnswer, ServerboundHello, ServerboundLoginAcknowledged,
};
use mcrs_minecraft_protocol::{WritePacket, uuid};
use mcrs_minecraft_session::SessionCall;
use mcrs_minecraft_text::Text;
use std::net::SocketAddr;

use crate::admission::{ChatSessionId, JoinBuckets, LoginReplies};
pub use crate::admission::{JoinLimits, JoinRate, NetworkCompressionThreshold};
use crate::admission_request::request_auth;
use crate::login_clock::{LoginStarted, start_login_clock};
pub use crate::login_settings::LoginSettings;
use crate::loopback_ops::{ServerProfile, grant_loopback_ops};
use crate::online_login::{
    HasJoinedLink, OnlineKeys, OnlineLogin, OnlineStart, cancel_has_joined_call,
    complete_has_joined_call, complete_key_exchange, finish_has_joined_calls, finish_key_tasks,
    handle_key_packet, handle_key_packet_26_3, handle_options_applied,
};
use crate::session_state::{LoginState, SessionsById};
use crate::singleplayer_profile::hello_profile;
use mcrs_minecraft_engine_bus::DisconnectCause;
use mcrs_minecraft_engine_tick::BirthClock;

use mcrs_minecraft_engine_bridge::{Departing, HostAnchorRef, SessionBundle};
use mcrs_minecraft_engine_session::PlayerSessionCounter;
use mcrs_minecraft_engine_shared::{GameProfile, OpList, WorldHost};

#[derive(Default)]
pub struct LoginPlugin {
    pub settings: LoginSettings,
}

impl LoginPlugin {
    #[must_use]
    pub fn offline() -> Self {
        Self {
            settings: LoginSettings {
                online_mode: false,
                ..LoginSettings::default()
            },
        }
    }
}

impl bevy_app::Plugin for LoginPlugin {
    fn build(&self, app: &mut bevy_app::App) {
        app.insert_resource(self.settings.clone());
        app.insert_resource(ChatSessionId(uuid::Uuid::new_v4()));
        app.init_resource::<BirthClock>();
        app.init_resource::<OpList>();
        app.init_resource::<ServerProfile>();
        app.init_resource::<NetworkCompressionThreshold>();
        app.init_resource::<JoinLimits>();
        app.init_resource::<JoinBuckets>();
        add_pre_game_pass(app);
        if self.settings.online_mode {
            let wake = app
                .world_mut()
                .get_resource_or_init::<TickWake>()
                .pre_game_waker();
            app.insert_resource(OnlineKeys::generate());
            app.insert_resource(HasJoinedLink::new(
                self.settings.max_session_calls,
                SessionCall::new(),
                wake,
            ));
        }
        app.add_observer(start_login_clock);
        app.add_observer(handle_hello_packet);
        app.add_observer(handle_custom_query_answer);
        app.add_observer(handle_key_packet);
        app.add_observer(handle_key_packet_26_3);
        app.add_observer(handle_options_applied);
        app.add_observer(handle_login_acknowledged);
        app.add_observer(cancel_has_joined_call);
        app.add_observer(complete_key_exchange);
        app.add_observer(complete_has_joined_call);
        app.add_observer(on_login_accepted);
        app.add_observer(grant_loopback_ops);
        app.add_systems(
            PreGamePass,
            (
                finish_key_tasks.run_if(resource_exists::<HasJoinedLink>),
                finish_has_joined_calls.run_if(resource_exists::<HasJoinedLink>),
                finish_awaiting_logins,
            )
                .chain()
                .in_set(NetworkSet::FinishLogins)
                .run_if(any_with_component::<LoginStarted>),
        );
        app.add_systems(
            bevy_app::Update,
            end_slow_logins
                .before(crate::shutdown::shutdown_system)
                .run_if(any_with_component::<LoginStarted>),
        );
    }

    fn finish(&self, app: &mut bevy_app::App) {
        let forwarding_on = app.world().contains_resource::<Forwarding>();
        if let Err(error) = self.settings.check_forwarding(forwarding_on) {
            tracing::error!("{error}");
            app.world_mut()
                .write_message(bevy_app::AppExit::from_code(2));
        }
    }
}

fn is_valid_player_name(name: &str) -> bool {
    name.len() <= 16 && name.bytes().all(|byte| (b'!'..=b'~').contains(&byte))
}

fn invalid_player_name_reason() -> Text {
    Text::translate(
        "disconnect.genericReason",
        [Text::text(
            "Internal Exception: java.lang.IllegalStateException: Invalid characters in username",
        )],
    )
}

#[derive(Component, Debug)]
pub struct AwaitingForwarding;

fn forwarded_profile(username: String, identity: ForwardedIdentity) -> GameProfile {
    GameProfile {
        id: identity.id,
        username,
        properties: identity.properties,
    }
}

pub(crate) fn handle_hello_packet(
    event: On<Received<ServerboundHello<'static>>>,
    mut query: Query<
        (&mut ServerSideConnection, Option<&ForwardedIdentity>),
        (
            Without<LoginState>,
            Without<AwaitingForwarding>,
            Without<OnlineLogin>,
        ),
    >,
    forwarding: Option<Res<Forwarding>>,
    mut online: OnlineStart,
    host: Option<Res<WorldHost>>,
    mut commands: Commands,
) {
    let (Ok((mut con, identity)), Some(pkt)) = (query.get_mut(event.entity), event.packet()) else {
        return;
    };
    if !is_valid_player_name(&pkt.username) {
        tracing::info!(name = ?pkt.username.0, "login refused: invalid characters in username");
        con.kick(
            commands.entity(event.entity),
            DisconnectCause::InvalidName,
            invalid_player_name_reason(),
        );
        return;
    }
    if let Some(identity) = identity.cloned() {
        let profile = forwarded_profile(pkt.username.0.to_owned(), identity);
        commands
            .entity(event.entity)
            .try_remove::<ForwardedIdentity>();
        request_auth(commands, event.entity, profile);
        return;
    }
    match forwarding.as_deref() {
        Some(Forwarding::Velocity(_)) => {
            con.raw
                .writer(&mut ConnectionBuffers::default())
                .write_packet(&forwarding_query());
            commands.entity(event.entity).try_insert(AwaitingForwarding);
            return;
        }
        Some(Forwarding::BungeeCord(_)) => {
            let refusal = ForwardingRefusal::NoForwardedData;
            tracing::info!(?refusal, "login refused: no forwarded identity");
            con.kick(
                commands.entity(event.entity),
                DisconnectCause::Forwarding,
                refusal.reason(),
            );
            return;
        }
        None => {}
    }
    let host = host.as_deref();
    let peer = con.peer();
    if online.required(host, &pkt.username, peer) {
        match online.begin(&mut con, &pkt.username) {
            Ok(started) => {
                commands.entity(event.entity).try_insert(started);
            }
            Err(reason) => {
                con.kick(
                    commands.entity(event.entity),
                    DisconnectCause::Internal,
                    reason,
                );
            }
        }
        return;
    }
    match hello_profile(&pkt.username, host, peer) {
        Ok(profile) => request_auth(commands, event.entity, profile),
        Err(reason) => {
            con.kick(
                commands.entity(event.entity),
                DisconnectCause::NotVerified,
                reason,
            );
        }
    }
}

pub(crate) fn handle_custom_query_answer(
    event: On<Received<ServerboundCustomQueryAnswer<'static>>>,
    mut query: Query<(&mut ServerSideConnection, Has<AwaitingForwarding>)>,
    forwarding: Option<Res<Forwarding>>,
    mut commands: Commands,
) {
    let connection = event.entity;
    let Ok((mut con, awaiting)) = query.get_mut(connection) else {
        return;
    };
    let checked = match (awaiting, forwarding.as_deref(), event.packet()) {
        (true, Some(Forwarding::Velocity(secret)), Some(answer)) => secret.check(&answer),
        _ => Err(ForwardingRefusal::UnexpectedAnswer),
    };
    let player = match checked {
        Ok(player) => player,
        Err(refusal) => {
            tracing::info!(?refusal, "login refused: forwarding answer");
            con.kick(
                commands.entity(connection),
                DisconnectCause::Forwarding,
                refusal.reason(),
            );
            return;
        }
    };
    let port = con.peer().nearest_addr().port();
    con.raw
        .set_peer(Peer::Known(SocketAddr::new(player.address, port)));
    commands
        .entity(connection)
        .try_remove::<AwaitingForwarding>();
    let profile = forwarded_profile(player.name, player.identity);
    request_auth(commands, connection, profile);
}

fn slow_login_reason() -> Text {
    Text::translate("multiplayer.disconnect.slow_login", Vec::new())
}

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::alloc_in_tick,
        reason = "builds the disconnect text only for a login that timed out"
    )
)]
#[cfg_attr(mcrs_lint, mcrs::alloc_sites(4))]
fn end_slow_logins(
    mut logins: Query<(
        Entity,
        &mut ServerSideConnection,
        &ConnectionState,
        &LoginStarted,
        Option<&LoginState>,
        Option<&GameProfile>,
    )>,
    departing: Query<(Entity, &Departing)>,
    clock: Res<BirthClock>,
    mut commands: Commands,
) {
    for (connection, mut con, &state, started, login, profile) in &mut logins {
        if state != ConnectionState::Login || !started.timed_out(*clock) {
            continue;
        }
        tracing::info!(name = ?profile.map(|profile| &profile.username), "login timed out");
        con.kick(
            commands.entity(connection),
            DisconnectCause::LoginTimedOut,
            slow_login_reason(),
        );
        let (Some(LoginState::AwaitingDeparture), Some(profile)) = (login, profile) else {
            continue;
        };
        for (record, departing) in &departing {
            if departing.profile.id == profile.id {
                tracing::warn!(
                    dim = ?departing.dim,
                    session = ?departing.session,
                    "a dimension never confirmed saving a departed player; no longer waiting for it"
                );
                commands.entity(record).try_despawn();
            }
        }
    }
}

fn finish_awaiting_logins(
    mut logins: Query<
        (Entity, &mut ServerSideConnection, &GameProfile, &LoginState),
        With<LoginStarted>,
    >,
    states: Query<&ConnectionState>,
    sessions: SessionsById,
    replies: LoginReplies,
    mut commands: Commands,
) {
    for (connection, mut con, profile, state) in &mut logins {
        let in_play = |connection| states.get(connection) == Ok(&ConnectionState::Game);
        if *state == LoginState::AwaitingDeparture && !sessions.in_world(profile.id, None, in_play)
        {
            replies.finish(&mut con, profile);
            con.raw.send_written();
            commands.entity(connection).try_insert(LoginState::Accepted);
        }
    }
}

pub(crate) fn handle_login_acknowledged(
    event: On<Received<ServerboundLoginAcknowledged>>,
    mut query: Query<(
        &mut ServerSideConnection,
        &ConnectionState,
        Option<&LoginState>,
    )>,
    mut commands: Commands,
) {
    let Ok((mut con, &state, login)) = query.get_mut(event.entity) else {
        return;
    };
    if state != ConnectionState::Login {
        return;
    }
    if login != Some(&LoginState::Accepted) {
        con.kick(
            commands.entity(event.entity),
            DisconnectCause::UnexpectedPacket,
            premature_acknowledgement_reason(),
        );
        return;
    }
    con.raw.login_acknowledged();
    commands
        .entity(event.entity)
        .try_remove::<LoginStarted>()
        .try_insert(ConnectionState::Configuration);
}

fn premature_acknowledgement_reason() -> Text {
    Text::translate(
        "disconnect.genericReason",
        [Text::text(
            "Internal Exception: unexpected login_acknowledged",
        )],
    )
}

pub(crate) fn on_login_accepted(
    trigger: On<Insert<LoginState>>,
    login_state: Query<(&LoginState, &GameProfile)>,
    mut session_counter: ResMut<PlayerSessionCounter>,
    mut commands: Commands,
) {
    let connection_entity = trigger.event().entity;
    let Ok((state, profile)) = login_state.get(connection_entity) else {
        return;
    };
    if *state != LoginState::Accepted {
        return;
    }

    let session = (profile.clone(), SessionBundle::new(session_counter.next()));
    commands
        .entity(connection_entity)
        .queue_silenced(move |mut connection: EntityWorldMut| {
            let host_anchor = connection.world_scope(|world| world.spawn_empty().id());
            connection.insert(HostAnchorRef(host_anchor));
            connection.world_scope(|world| {
                if let Ok(mut anchor) = world.get_entity_mut(host_anchor) {
                    anchor.insert(session);
                }
            });
        });
}

#[cfg(test)]
mod tests {
    use super::{LoginPlugin, LoginSettings, is_valid_player_name};
    use crate::login_settings::LoginConfigError;

    #[test]
    fn forwarding_and_online_mode_exclude_each_other() {
        let online = LoginSettings::default();
        let offline = LoginPlugin::offline().settings;
        assert_eq!(
            online.check_forwarding(true),
            Err(LoginConfigError::ForwardingWithOnlineMode)
        );
        assert_eq!(online.check_forwarding(false), Ok(()));
        assert_eq!(offline.check_forwarding(true), Ok(()));
    }

    #[test]
    fn a_player_name_is_printable_ascii_other_than_space() {
        for accepted in ["!", "~", "Steve_01", "!~"] {
            assert!(is_valid_player_name(accepted), "{accepted:?}");
        }
        for refused in [
            " ", "St eve", "\u{7f}", "\u{0}", "\n", "Stеve", "§cSteve", "Ünal",
        ] {
            assert!(!is_valid_player_name(refused), "{refused:?}");
        }
    }
}
