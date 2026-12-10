use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::event::EntityEvent;
use bevy_ecs::lifecycle::{Add, Insert};
use bevy_ecs::prelude::{On, Query};
use bevy_ecs::query::{Has, With, Without};
use bevy_ecs::resource::Resource;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::common_conditions::any_with_component;
use bevy_ecs::schedule::common_conditions::resource_exists;
use bevy_ecs::system::{Commands, Res, ResMut, SystemParam};
use mcrs_minecraft_network::client::offline_player_uuid;
use mcrs_minecraft_network::connect::TokenBucket;
use mcrs_minecraft_network::event::Received;
use mcrs_minecraft_network::{
    ConnectionState, ForwardingRefusal, ForwardingSecret, ServerSideConnection, forwarding_query,
};
use mcrs_minecraft_protocol::packets::login::serverbound::{
    ServerboundCustomQueryAnswer, ServerboundHello, ServerboundLoginAcknowledged,
};
use mcrs_minecraft_protocol::{CompressionThreshold, WritePacket, uuid};
use mcrs_minecraft_session::{DEFAULT_HAS_JOINED_URL, SessionCall};
use mcrs_minecraft_text::Text;
use std::collections::HashMap;
use std::fmt;
use std::net::{IpAddr, SocketAddr};
use std::time::Duration;

use crate::loopback_ops::{ServerProfile, grant_loopback_ops};
use crate::online_login::{
    HasJoinedCall, HasJoinedLink, OnlineKeys, OnlineLogin, OnlineStart, cancel_has_joined_call,
    finish_has_joined_calls, finish_key_tasks, handle_key_packet, handle_key_packet_26_3,
    handle_options_applied, refuse_login, session_has_joined_call,
};
use crate::session_state::{
    LoginState, SessionsById, client_protocol, disconnect, duplicate_login_reason,
};

use mcrs_minecraft_engine_bridge::{Departing, HostAnchorRef, SessionBundle};
use mcrs_minecraft_engine_session::{Place, PlayerSessionCounter};
use mcrs_minecraft_engine_shared::{GameProfile, OpList};

#[derive(Resource, Clone, Copy, Debug)]
pub struct ChatSessionId(pub uuid::Uuid);

#[derive(Resource, Clone, Copy, Debug)]
pub struct NetworkCompressionThreshold(pub i32);

impl Default for NetworkCompressionThreshold {
    fn default() -> Self {
        Self(256)
    }
}

#[derive(Resource, Clone, Debug)]
pub struct LoginSettings {
    pub online_mode: bool,
    pub prevent_proxy_connections: bool,
    pub key_rotation_period: Duration,
    pub has_joined_url: String,
    pub max_session_calls: usize,
    pub has_joined_call: HasJoinedCall,
}

impl Default for LoginSettings {
    fn default() -> Self {
        Self {
            online_mode: true,
            prevent_proxy_connections: false,
            key_rotation_period: Duration::from_secs(60),
            has_joined_url: DEFAULT_HAS_JOINED_URL.to_owned(),
            max_session_calls: 4,
            has_joined_call: session_has_joined_call,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum LoginConfigError {
    ForwardingWithOnlineMode,
}

impl fmt::Display for LoginConfigError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ForwardingWithOnlineMode => {
                formatter.write_str(
                    "proxy forwarding and online mode are both on; set MCRS_ONLINE_MODE=off or MCRS_FORWARDING=off",
                )
            }
        }
    }
}

impl core::error::Error for LoginConfigError {}

impl LoginSettings {
    pub fn check_forwarding(&self, forwarding_on: bool) -> Result<(), LoginConfigError> {
        if forwarding_on && self.online_mode {
            return Err(LoginConfigError::ForwardingWithOnlineMode);
        }
        Ok(())
    }
}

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
        app.init_resource::<ServerTicks>();
        app.init_resource::<OpList>();
        app.init_resource::<ServerProfile>();
        app.init_resource::<NetworkCompressionThreshold>();
        app.init_resource::<JoinLimits>();
        app.init_resource::<JoinBuckets>();
        if self.settings.online_mode {
            app.insert_resource(OnlineKeys::generate());
            app.insert_resource(HasJoinedLink::new(
                self.settings.max_session_calls,
                SessionCall::new(),
            ));
        }
        app.add_systems(
            bevy_app::First,
            advance_server_ticks.after(bevy_ecs::message::MessageUpdateSystems),
        );
        app.add_observer(start_login_clock);
        app.add_observer(handle_hello_packet);
        app.add_observer(handle_custom_query_answer);
        app.add_observer(handle_key_packet);
        app.add_observer(handle_key_packet_26_3);
        app.add_observer(handle_options_applied);
        app.add_observer(handle_login_acknowledged);
        app.add_observer(cancel_has_joined_call);
        app.add_observer(admit_awaiting_login);
        app.add_observer(on_login_accepted);
        app.add_observer(grant_loopback_ops);
        app.add_systems(
            bevy_app::Update,
            (
                finish_key_tasks.run_if(resource_exists::<HasJoinedLink>),
                finish_has_joined_calls.run_if(resource_exists::<HasJoinedLink>),
                end_slow_logins,
                finish_awaiting_logins,
            )
                .chain()
                .after(mcrs_minecraft_network::event::run_event_loop)
                .before(crate::configuration::request_initial_player_spawn)
                .before(crate::shutdown::shutdown_system)
                .run_if(any_with_component::<LoginStarted>),
        );
    }
}

const MAX_TICKS_BEFORE_LOGIN: u64 = 600;

#[derive(Resource, Default, Debug, Clone, Copy)]
pub(crate) struct ServerTicks(u64);

impl ServerTicks {
    pub(crate) fn elapsed(self) -> Duration {
        Duration::from_millis(self.0.saturating_mul(50))
    }
}

#[derive(Component, Debug, Clone, Copy)]
struct LoginStarted(u64);

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::ungated_system,
        reason = "counts every server tick, and the login timeout measures its age against this count"
    )
)]
fn advance_server_ticks(mut ticks: ResMut<ServerTicks>) {
    ticks.0 += 1;
}

fn start_login_clock(
    trigger: On<Add<ConnectionState>>,
    states: Query<&ConnectionState>,
    ticks: Res<ServerTicks>,
    mut commands: Commands,
) {
    let connection = trigger.event().entity;
    if states.get(connection) == Ok(&ConnectionState::Login) {
        commands.entity(connection).insert(LoginStarted(ticks.0));
    }
}

#[derive(Resource, Clone, Debug, PartialEq, Eq)]
pub struct SingleplayerProfile {
    pub name: String,
    pub id: uuid::Uuid,
}

pub(crate) fn hello_profile(username: &str, host: Option<&SingleplayerProfile>) -> GameProfile {
    let (id, username) = match host {
        Some(host) if host.name.eq_ignore_ascii_case(username) => (host.id, host.name.clone()),
        _ => (offline_player_uuid(username), username.to_owned()),
    };
    GameProfile {
        id,
        username,
        properties: Vec::new(),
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

fn server_full_reason() -> Text {
    Text::translate("multiplayer.disconnect.server_full", Vec::new())
}

fn too_many_connections_reason() -> Text {
    Text::text("Too many connections from your address")
}

fn too_many_logins_reason() -> Text {
    Text::text("Too many logins from your address. Wait a few seconds and try again.")
}

#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct JoinLimits {
    pub max_players: u32,
    pub per_ip: Option<u32>,
    pub join_rate: Option<JoinRate>,
}

impl Default for JoinLimits {
    fn default() -> Self {
        Self {
            max_players: 20,
            per_ip: Some(5),
            join_rate: Some(JoinRate {
                capacity: 3,
                period: Duration::from_secs(4),
            }),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct JoinRate {
    pub capacity: u32,
    pub period: Duration,
}

#[derive(Resource, Default)]
struct JoinBuckets(HashMap<IpAddr, TokenBucket>);

#[derive(Component, Debug)]
pub struct AwaitingAdmission(pub GameProfile);

#[derive(EntityEvent, Clone, Copy, Debug, PartialEq, Eq)]
pub struct LoginGate {
    #[event_target]
    pub connection: Entity,
}

#[derive(Component, Debug)]
pub struct LoginRefusal(pub Text);

#[derive(EntityEvent, Clone, Copy, Debug, PartialEq, Eq)]
struct AdmissionDue {
    #[event_target]
    connection: Entity,
}

fn admit_awaiting_login(
    due: On<AdmissionDue>,
    mut awaiting: Query<
        (
            &mut ServerSideConnection,
            &AwaitingAdmission,
            Option<&LoginRefusal>,
        ),
        Without<LoginState>,
    >,
    mut admission: Admission,
) {
    let connection = due.connection;
    let Ok((mut con, AwaitingAdmission(profile), refusal)) = awaiting.get_mut(connection) else {
        return;
    };
    admission.end_awaiting(connection);
    if let Some(LoginRefusal(reason)) = refusal {
        let reason = reason.clone();
        admission.refuse(connection, &mut con, reason);
    } else {
        let profile = profile.clone();
        admission.admit(connection, &mut con, profile);
    }
}

pub(crate) fn request_admission(mut commands: Commands, connection: Entity, profile: GameProfile) {
    commands
        .entity(connection)
        .insert(AwaitingAdmission(profile));
    commands.trigger(LoginGate { connection });
    commands.trigger(AdmissionDue { connection });
}

#[derive(SystemParam)]
pub struct LoginReplies<'w> {
    session_id: Res<'w, ChatSessionId>,
    compression: Res<'w, NetworkCompressionThreshold>,
}

impl LoginReplies<'_> {
    fn announce_compression(&self, con: &mut ServerSideConnection) {
        if self.compression.0 >= 0 {
            con.raw
                .announce_compression(CompressionThreshold(self.compression.0));
        }
    }

    fn finish(&self, con: &mut ServerSideConnection, profile: &GameProfile) {
        con.raw.finish_login(profile.into(), self.session_id.0);
    }
}

#[derive(Resource, Clone, Debug)]
pub struct ProxyForwarding(pub ForwardingSecret);

#[derive(Component, Debug)]
pub struct AwaitingForwarding;

#[derive(SystemParam)]
pub struct Admission<'w, 's> {
    session_connections: Query<
        'w,
        's,
        (
            &'static mut ServerSideConnection,
            &'static ConnectionState,
            &'static LoginState,
            &'static GameProfile,
        ),
    >,
    sessions: SessionsById<'w, 's>,
    replies: LoginReplies<'w>,
    host: Option<Res<'w, SingleplayerProfile>>,
    limits: Res<'w, JoinLimits>,
    join_buckets: ResMut<'w, JoinBuckets>,
    commands: Commands<'w, 's>,
}

impl Admission<'_, '_> {
    fn end_connection(&mut self, connection: Entity) {
        self.commands
            .entity(connection)
            .remove::<ServerSideConnection>();
    }

    fn refuse(&mut self, connection: Entity, con: &mut ServerSideConnection, reason: Text) {
        refuse_login(self.commands.reborrow(), connection, con, reason);
    }

    fn await_forwarding(&mut self, connection: Entity) {
        self.commands.entity(connection).insert(AwaitingForwarding);
    }

    fn finish_forwarding(&mut self, connection: Entity) {
        self.commands
            .entity(connection)
            .remove::<AwaitingForwarding>();
    }

    fn hello_profile(&self, username: &str) -> GameProfile {
        hello_profile(username, self.host.as_deref())
    }

    fn request_admission(&mut self, connection: Entity, profile: GameProfile) {
        request_admission(self.commands.reborrow(), connection, profile);
    }

    fn end_awaiting(&mut self, connection: Entity) {
        self.commands
            .entity(connection)
            .remove::<(AwaitingAdmission, LoginRefusal)>();
    }

    fn refuse_unexpected_answer(&mut self, connection: Entity) {
        let Ok((mut con, &state, &login, _)) = self.session_connections.get_mut(connection) else {
            return;
        };
        disconnect(
            &mut con,
            client_protocol(state, Some(&login)),
            ForwardingRefusal::UnexpectedAnswer.reason(),
        );
        self.end_connection(connection);
    }

    fn limit_refusal(&mut self, ip: IpAddr, id: uuid::Uuid) -> Option<Text> {
        let ip = ip.to_canonical();
        let joined = || {
            self.session_connections
                .iter()
                .filter(|(.., profile)| profile.id != id)
        };
        if joined().count() >= self.limits.max_players as usize {
            return Some(server_full_reason());
        }
        if ip.is_loopback() {
            return None;
        }
        if let Some(cap) = self.limits.per_ip {
            let from_ip = joined()
                .filter(|(con, ..)| con.remote_addr().ip().to_canonical() == ip)
                .count();
            if from_ip >= cap as usize {
                return Some(too_many_connections_reason());
            }
        }
        if let Some(rate) = self.limits.join_rate {
            let refill = 1.0 / rate.period.as_secs_f32();
            self.join_buckets
                .0
                .retain(|_, bucket| !bucket.is_full(rate.capacity, refill));
            let bucket = self
                .join_buckets
                .0
                .entry(ip)
                .or_insert_with(|| TokenBucket::new(rate.capacity));
            if !bucket.consume(rate.capacity, refill) {
                return Some(too_many_logins_reason());
            }
        }
        None
    }

    fn admit(&mut self, connection: Entity, con: &mut ServerSideConnection, profile: GameProfile) {
        if let Some(reason) = self.limit_refusal(con.remote_addr().ip(), profile.id) {
            tracing::info!(name = %profile.username, "login refused: {reason:?}");
            self.refuse(connection, con, reason);
            return;
        }
        tracing::debug!(?profile, "login hello");
        self.replies.announce_compression(con);
        let mut must_wait = self.sessions.saving(profile.id);
        for (_, place, other) in self.sessions.of(profile.id) {
            let other = other.and_then(|entity| {
                let (con, &state, ..) = self.session_connections.get_mut(entity).ok()?;
                Some((entity, con, state))
            });
            let in_play = matches!(other, Some((_, _, ConnectionState::Game)));
            if place == Place::Unplaced && !in_play {
                continue;
            }
            must_wait = true;
            if let Some((other_connection, mut other, state)) = other {
                tracing::info!(name = %profile.username, "a new login under the same id ends the session");
                disconnect(&mut other, state, duplicate_login_reason());
                self.commands
                    .entity(other_connection)
                    .remove::<ServerSideConnection>();
            }
        }
        if must_wait {
            self.commands
                .entity(connection)
                .insert((profile, LoginState::AwaitingDeparture));
        } else {
            self.replies.finish(con, &profile);
            self.commands
                .entity(connection)
                .insert((profile, LoginState::Accepted));
        }
    }
}

pub(crate) fn handle_hello_packet(
    event: On<Received<ServerboundHello<'static>>>,
    mut query: Query<
        &mut ServerSideConnection,
        (
            Without<LoginState>,
            Without<AwaitingForwarding>,
            Without<OnlineLogin>,
        ),
    >,
    forwarding: Option<Res<ProxyForwarding>>,
    mut online: OnlineStart,
    mut admission: Admission,
) {
    let (Ok(mut con), Some(pkt)) = (query.get_mut(event.entity), event.packet()) else {
        return;
    };
    if !is_valid_player_name(&pkt.username) {
        tracing::info!(name = ?pkt.username.0, "login refused: invalid characters in username");
        admission.refuse(event.entity, &mut con, invalid_player_name_reason());
        return;
    }
    if forwarding.is_some() {
        con.write_packet(&forwarding_query());
        admission.await_forwarding(event.entity);
        return;
    }
    if online.required(admission.host.as_deref(), &pkt.username) {
        match online.begin(&mut con, &pkt.username) {
            Ok(started) => {
                admission.commands.entity(event.entity).insert(started);
            }
            Err(reason) => admission.refuse(event.entity, &mut con, reason),
        }
        return;
    }
    let profile = admission.hello_profile(&pkt.username);
    admission.request_admission(event.entity, profile);
}

pub(crate) fn handle_custom_query_answer(
    event: On<Received<ServerboundCustomQueryAnswer<'static>>>,
    mut query: Query<(&mut ServerSideConnection, Has<AwaitingForwarding>), Without<LoginState>>,
    forwarding: Option<Res<ProxyForwarding>>,
    mut admission: Admission,
) {
    let connection = event.entity;
    let Ok((mut con, awaiting)) = query.get_mut(connection) else {
        admission.refuse_unexpected_answer(connection);
        return;
    };
    let checked = match (awaiting, forwarding, event.packet()) {
        (true, Some(forwarding), Some(answer)) => forwarding.0.check(&answer),
        _ => Err(ForwardingRefusal::UnexpectedAnswer),
    };
    let player = match checked {
        Ok(player) => player,
        Err(refusal) => {
            tracing::info!(?refusal, "login refused: forwarding answer");
            admission.refuse(connection, &mut con, refusal.reason());
            return;
        }
    };
    let port = con.remote_addr().port();
    let forwarded = SocketAddr::new(player.address, port);
    if con.raw.remote_addr != forwarded {
        con.raw.remote_addr = forwarded;
    }
    admission.finish_forwarding(connection);
    let profile = GameProfile {
        id: player.id,
        username: player.name,
        properties: player.properties,
    };
    admission.request_admission(connection, profile);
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
#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::blocking_in_system,
        reason = "the disconnect of a connection stamps the wall clock of the packet handover"
    )
)]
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
    ticks: Res<ServerTicks>,
    mut commands: Commands,
) {
    for (connection, mut con, &state, started, login, profile) in &mut logins {
        if state != ConnectionState::Login || ticks.0 - started.0 <= MAX_TICKS_BEFORE_LOGIN {
            continue;
        }
        tracing::info!(name = ?profile.map(|profile| &profile.username), "login timed out");
        disconnect(&mut con, client_protocol(state, login), slow_login_reason());
        commands.entity(connection).remove::<ServerSideConnection>();
        let (Some(LoginState::AwaitingDeparture), Some(profile)) = (login, profile) else {
            continue;
        };
        for (record, departing) in &departing {
            if departing.id == profile.id {
                tracing::warn!(
                    dim = ?departing.dim,
                    session = ?departing.session,
                    "a dimension never confirmed saving a departed player; no longer waiting for it"
                );
                commands.entity(record).despawn();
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
            commands.entity(connection).insert(LoginState::Accepted);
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
        disconnect(&mut con, state, premature_acknowledgement_reason());
        commands
            .entity(event.entity)
            .remove::<ServerSideConnection>();
        return;
    }
    con.raw.login_acknowledged();
    commands
        .entity(event.entity)
        .remove::<LoginStarted>()
        .insert(ConnectionState::Configuration);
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

    let host_anchor = commands
        .spawn((profile.clone(), SessionBundle::new(session_counter.next())))
        .id();
    commands
        .entity(connection_entity)
        .insert(HostAnchorRef(host_anchor));
}

#[cfg(test)]
mod tests {
    use super::{LoginConfigError, LoginPlugin, LoginSettings, is_valid_player_name};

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
