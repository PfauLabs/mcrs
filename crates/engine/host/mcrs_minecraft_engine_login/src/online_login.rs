use std::collections::VecDeque;
use std::fmt;
use std::mem;
use std::net::IpAddr;
use std::time::Duration;

use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::prelude::{On, Query};
use bevy_ecs::query::{Has, With};
use bevy_ecs::resource::Resource;
use bevy_ecs::system::{Commands, Res, ResMut, SystemParam};
use bevy_tasks::futures::check_ready;
use bevy_tasks::{AsyncComputeTaskPool, IoTaskPool, Task};
use mcrs_minecraft_core::VERSION;
use mcrs_minecraft_engine_shared::GameProfile;
use mcrs_minecraft_key_exchange::{
    CipherKeys, EstablishedKeys, RSA_SERVER_ID, RotatingKeyPair, RsaExchange, X25519_SERVER_ID,
    X25519Exchange, X25519LoginError,
};
use mcrs_minecraft_login_rsa::{EncryptedKeyExchange, RsaLoginError, RsaServerKey};
use mcrs_minecraft_network::event::Received;
use mcrs_minecraft_network::{ConnectionState, ServerSideConnection};
use mcrs_minecraft_protocol::packets::login::clientbound::{
    ClientboundApplyOptions, ClientboundKey, OptionFlags,
};
use mcrs_minecraft_protocol::packets::login::serverbound::{
    ServerboundKey, ServerboundOptionsApplied,
};
use mcrs_minecraft_protocol::packets::login_26_3;
use mcrs_minecraft_protocol::{Bounded, KeyForm, Packet, SwitchMode, WritePacket};
use mcrs_minecraft_session::{HasJoinedClass, HasJoinedRequest, SessionCall};
use mcrs_minecraft_text::Text;

use crate::login::{
    LoginSettings, ServerTicks, SingleplayerProfile, hello_profile, request_admission,
};
use crate::session_state::disconnect;

pub type HasJoinedCall = fn(&HasJoinedRequest<'_>) -> HasJoinedClass;

pub(crate) fn session_has_joined_call(request: &HasJoinedRequest<'_>) -> HasJoinedClass {
    SessionCall::new().has_joined(request)
}

#[derive(Debug)]
enum KeyFailure {
    Rsa(RsaLoginError),
    X25519(X25519LoginError),
}

impl fmt::Display for KeyFailure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Rsa(error) => error.fmt(formatter),
            Self::X25519(error) => error.fmt(formatter),
        }
    }
}

#[derive(Resource)]
pub(crate) struct OnlineKeys {
    rotating: RotatingKeyPair,
    rsa: Option<RsaServerKey>,
}

impl OnlineKeys {
    pub(crate) fn generate() -> Self {
        let mut rng = rand::rng();
        Self {
            rotating: RotatingKeyPair::new(&mut rng, Duration::ZERO),
            rsa: RsaServerKey::generate(&mut rng).ok(),
        }
    }
}

#[derive(Resource, Default)]
pub(crate) struct HasJoinedQueue(VecDeque<Entity>);

enum KeyExchange {
    Rsa(RsaExchange),
    X25519(X25519Exchange),
}

#[derive(Component)]
pub(crate) struct OnlineLogin;

#[derive(Component)]
pub(crate) struct AwaitingKey {
    exchange: Option<KeyExchange>,
    name: String,
}

#[derive(Component)]
pub(crate) struct KeyTask {
    task: Task<Result<EstablishedKeys, KeyFailure>>,
    name: String,
}

#[derive(Component)]
pub(crate) struct HasJoinedQueued {
    name: String,
    server_hash: String,
    client_ip: Option<IpAddr>,
    deferred_keys: Option<CipherKeys>,
}

#[derive(Component)]
pub(crate) struct HasJoinedTask {
    task: Task<HasJoinedClass>,
    name: String,
    deferred_keys: Option<CipherKeys>,
}

struct Release {
    profile: GameProfile,
    keys: CipherKeys,
}

#[derive(Component)]
pub(crate) struct AwaitingOptionsApplied(Option<Release>);

const KEY_EXCHANGE_FAILED: &str = "key exchange failed";

fn internal_exception(detail: impl fmt::Display) -> Text {
    Text::translate(
        "disconnect.genericReason",
        [Text::text(format!("Internal Exception: {detail}"))],
    )
}

pub(crate) fn refuse_login(
    commands: &mut Commands,
    connection: Entity,
    con: &mut ServerSideConnection,
    reason: Text,
) {
    disconnect(con, ConnectionState::Login, reason);
    commands.entity(connection).remove::<ServerSideConnection>();
}

#[derive(SystemParam)]
pub(crate) struct OnlineStart<'w> {
    settings: Res<'w, LoginSettings>,
    keys: Option<ResMut<'w, OnlineKeys>>,
    ticks: Res<'w, ServerTicks>,
}

impl OnlineStart<'_> {
    pub(crate) fn required(&self, owner: Option<&SingleplayerProfile>, name: &str) -> bool {
        self.settings.online_mode
            && !owner.is_some_and(|owner| owner.name.eq_ignore_ascii_case(name))
    }

    pub(crate) fn begin(
        &mut self,
        con: &mut ServerSideConnection,
        name: &str,
    ) -> Result<(OnlineLogin, AwaitingKey), Text> {
        let Some(keys) = self.keys.as_deref_mut() else {
            return Err(internal_exception("the server has no login keys"));
        };
        let version = con.raw.login_version();
        let mut rng = rand::rng();
        let exchange = match version.key_form() {
            KeyForm::X25519 => {
                let protocol = u32::try_from(version.protocol_version())
                    .map_err(|_| internal_exception("the protocol version is negative"))?;
                let exchange = X25519Exchange::begin(
                    &mut keys.rotating,
                    &mut rng,
                    self.ticks.elapsed(),
                    self.settings.key_rotation_period,
                    protocol,
                    name,
                );
                let data = exchange.key_data();
                con.write_packet(&ClientboundKey {
                    salt: data.salt,
                    server_id: Bounded(X25519_SERVER_ID),
                    server_key: Bounded(&data.server_key),
                    authenticate: true,
                });
                KeyExchange::X25519(exchange)
            }
            KeyForm::Rsa => {
                let Some(rsa) = &keys.rsa else {
                    return Err(internal_exception("the server has no RSA key"));
                };
                let exchange = RsaExchange::begin(&mut rng);
                let data = exchange.key_data();
                con.write_packet(&login_26_3::clientbound::ClientboundHello {
                    server_id: Bounded(RSA_SERVER_ID),
                    public_key: rsa.public_der(),
                    verify_token: &data.challenge,
                    authenticate: true,
                });
                con.raw
                    .hold_inbound_after(login_26_3::serverbound::ServerboundKey::ID);
                KeyExchange::Rsa(exchange)
            }
        };
        Ok((
            OnlineLogin,
            AwaitingKey {
                exchange: Some(exchange),
                name: name.to_owned(),
            },
        ))
    }
}

fn spawn_key_task(
    work: impl FnOnce() -> Result<EstablishedKeys, KeyFailure> + Send + 'static,
) -> Option<Task<Result<EstablishedKeys, KeyFailure>>> {
    let pool = AsyncComputeTaskPool::try_get()?;
    Some(pool.spawn(async move { work() }))
}

fn take_exchange(awaiting: Option<&mut AwaitingKey>) -> Option<(KeyExchange, String)> {
    let awaiting = awaiting?;
    let exchange = awaiting.exchange.take()?;
    Some((exchange, mem::take(&mut awaiting.name)))
}

fn start_key_task(
    commands: &mut Commands,
    connection: Entity,
    con: &mut ServerSideConnection,
    name: String,
    task: Option<Task<Result<EstablishedKeys, KeyFailure>>>,
) {
    let Some(task) = task else {
        let reason = internal_exception("no task pool for the key exchange");
        refuse_login(commands, connection, con, reason);
        return;
    };
    commands
        .entity(connection)
        .remove::<AwaitingKey>()
        .insert(KeyTask { task, name });
}

fn unexpected_packet(
    commands: &mut Commands,
    connection: Entity,
    con: &mut ServerSideConnection,
    packet: &str,
) {
    tracing::info!(packet, "login refused: packet in the wrong state");
    let reason = internal_exception(format_args!("unexpected {packet}"));
    refuse_login(commands, connection, con, reason);
}

pub(crate) fn handle_key_packet(
    event: On<Received<ServerboundKey<'static>>>,
    mut logins: Query<(&mut ServerSideConnection, Option<&mut AwaitingKey>)>,
    mut commands: Commands,
) {
    let connection = event.entity;
    let (Ok((mut con, awaiting)), Some(packet)) = (logins.get_mut(connection), event.packet())
    else {
        return;
    };
    let Some((KeyExchange::X25519(exchange), name)) =
        take_exchange(awaiting.map(|a| a.into_inner()))
    else {
        unexpected_packet(&mut commands, connection, &mut con, "key");
        return;
    };
    let client_key = packet.client_key.0.to_vec();
    let signature = packet.signature;
    let task = spawn_key_task(move || {
        exchange
            .finish(&client_key, &signature)
            .map_err(KeyFailure::X25519)
    });
    start_key_task(&mut commands, connection, &mut con, name, task);
}

pub(crate) fn handle_key_packet_26_3(
    event: On<Received<login_26_3::serverbound::ServerboundKey<'static>>>,
    mut logins: Query<(&mut ServerSideConnection, Option<&mut AwaitingKey>)>,
    keys: Option<Res<OnlineKeys>>,
    mut commands: Commands,
) {
    let connection = event.entity;
    let (Ok((mut con, awaiting)), Some(packet)) = (logins.get_mut(connection), event.packet())
    else {
        return;
    };
    let rsa = keys.and_then(|keys| keys.rsa.clone());
    let (Some((KeyExchange::Rsa(exchange), name)), Some(rsa)) =
        (take_exchange(awaiting.map(|a| a.into_inner())), rsa)
    else {
        unexpected_packet(&mut commands, connection, &mut con, "key");
        return;
    };
    let encrypted = EncryptedKeyExchange {
        secret: packet.shared_secret.to_vec(),
        challenge: packet.verify_token.to_vec(),
    };
    let task = spawn_key_task(move || {
        exchange
            .finish(&rsa, &mut rand::rng(), &encrypted)
            .map_err(KeyFailure::Rsa)
    });
    start_key_task(&mut commands, connection, &mut con, name, task);
}

pub(crate) fn finish_key_tasks(
    mut logins: Query<(Entity, &mut KeyTask, Option<&mut ServerSideConnection>)>,
    settings: Res<LoginSettings>,
    mut queue: ResMut<HasJoinedQueue>,
    mut commands: Commands,
) {
    for (connection, mut key_task, con) in &mut logins {
        let Some(outcome) = check_ready(&mut key_task.task) else {
            continue;
        };
        commands.entity(connection).remove::<KeyTask>();
        let Some(mut con) = con else {
            continue;
        };
        let established = match outcome {
            Ok(established) => established,
            Err(failure) => {
                tracing::info!(%failure, "login refused: key exchange");
                if let KeyFailure::Rsa(RsaLoginError::ChallengeMismatch { secret }) = &failure {
                    let keys = CipherKeys::shared_secret(*secret.as_bytes());
                    con.raw.switch_cipher_outbound(keys.outbound);
                }
                refuse_login(
                    &mut commands,
                    connection,
                    &mut con,
                    internal_exception(KEY_EXCHANGE_FAILED),
                );
                continue;
            }
        };
        let deferred_keys = match con.raw.login_version().switch_mode() {
            SwitchMode::Immediate => {
                con.raw.switch_cipher_inbound(established.keys.inbound);
                con.raw.switch_cipher_outbound(established.keys.outbound);
                None
            }
            SwitchMode::Acknowledged => Some(established.keys),
        };
        let client_ip = settings
            .prevent_proxy_connections
            .then(|| con.remote_addr().ip().to_canonical());
        commands.entity(connection).insert(HasJoinedQueued {
            name: mem::take(&mut key_task.name),
            server_hash: established.server_hash,
            client_ip,
            deferred_keys,
        });
        queue.0.push_back(connection);
    }
}

pub(crate) fn start_has_joined_calls(
    mut queue: ResMut<HasJoinedQueue>,
    in_flight: Query<(), With<HasJoinedTask>>,
    queued: Query<(&HasJoinedQueued, Has<ServerSideConnection>)>,
    settings: Res<LoginSettings>,
    mut commands: Commands,
) {
    let mut running = in_flight.iter().count();
    while running < settings.max_session_calls {
        let Some(connection) = queue.0.pop_front() else {
            break;
        };
        let Ok((call, connected)) = queued.get(connection) else {
            continue;
        };
        if !connected {
            commands.entity(connection).remove::<HasJoinedQueued>();
            continue;
        }
        let Some(pool) = IoTaskPool::try_get() else {
            queue.0.push_front(connection);
            break;
        };
        let has_joined = settings.has_joined_call;
        let url = settings.has_joined_url.clone();
        let (name, server_hash, client_ip) =
            (call.name.clone(), call.server_hash.clone(), call.client_ip);
        let task = pool.spawn(async move {
            has_joined(&HasJoinedRequest {
                url: &url,
                client_version: VERSION.id,
                username: &name,
                server_hash: &server_hash,
                client_ip,
            })
        });
        commands
            .entity(connection)
            .remove::<HasJoinedQueued>()
            .insert(HasJoinedTask {
                task,
                name: call.name.clone(),
                deferred_keys: call.deferred_keys.clone(),
            });
        running += 1;
    }
}

fn unverified_reason() -> Text {
    Text::translate("multiplayer.disconnect.unverified_username", Vec::new())
}

fn authservers_down_reason() -> Text {
    Text::translate("multiplayer.disconnect.authservers_down", Vec::new())
}

pub(crate) fn finish_has_joined_calls(
    mut calls: Query<(
        Entity,
        &mut HasJoinedTask,
        Option<&mut ServerSideConnection>,
    )>,
    host: Option<Res<SingleplayerProfile>>,
    mut commands: Commands,
) {
    for (connection, mut call, con) in &mut calls {
        let Some(class) = check_ready(&mut call.task) else {
            continue;
        };
        commands.entity(connection).remove::<HasJoinedTask>();
        let Some(mut con) = con else {
            continue;
        };
        let name = mem::take(&mut call.name);
        let profile = match class {
            HasJoinedClass::Verified(verified) => GameProfile {
                id: verified.id,
                username: name,
                properties: verified.properties,
            },
            _ if host.is_some() => hello_profile(&name, host.as_deref()),
            HasJoinedClass::Unavailable => {
                tracing::info!(%name, "login refused: the session server is unavailable");
                refuse_login(
                    &mut commands,
                    connection,
                    &mut con,
                    authservers_down_reason(),
                );
                continue;
            }
            _ => {
                tracing::info!(%name, "login refused: the session server did not confirm the join");
                refuse_login(&mut commands, connection, &mut con, unverified_reason());
                continue;
            }
        };
        let Some(keys) = call.deferred_keys.take() else {
            request_admission(&mut commands, connection, profile);
            continue;
        };
        con.write_packet(&ClientboundApplyOptions {
            options: OptionFlags::new().with_cipher(true),
        });
        con.raw
            .switch_cipher_inbound_after(ServerboundOptionsApplied::ID, keys.inbound.clone());
        commands
            .entity(connection)
            .insert(AwaitingOptionsApplied(Some(Release { profile, keys })));
    }
}

pub(crate) fn handle_options_applied(
    event: On<Received<ServerboundOptionsApplied>>,
    mut logins: Query<(
        &mut ServerSideConnection,
        Option<&mut AwaitingOptionsApplied>,
    )>,
    mut commands: Commands,
) {
    let connection = event.entity;
    let Ok((mut con, awaiting)) = logins.get_mut(connection) else {
        return;
    };
    let Some(Release { profile, keys }) = awaiting.and_then(|mut awaiting| awaiting.0.take())
    else {
        unexpected_packet(&mut commands, connection, &mut con, "options_applied");
        return;
    };
    con.raw.switch_cipher_outbound(keys.outbound);
    commands
        .entity(connection)
        .remove::<AwaitingOptionsApplied>();
    request_admission(&mut commands, connection, profile);
}
