use std::fmt;
use std::mem;
use std::time::Duration;

use bevy_ecs::change_detection::Mut;
use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::event::EntityEvent;
use bevy_ecs::lifecycle::Remove;
use bevy_ecs::prelude::{On, Query};
use bevy_ecs::query::With;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::{Commands, Res, ResMut, SystemParam};
use bevy_tasks::{AsyncComputeTaskPool, Task};
use mcrs_engine_link::{Link, Placement};
use mcrs_minecraft_engine_connection::{ConnectionBuffers, ServerSideConnection, TickWake};
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_engine_shared::{GameProfile, WorldHost};
use mcrs_minecraft_key_exchange::{
    EstablishedKeys, RSA_SERVER_ID, RotatingKeyPair, RsaExchange, StreamKeyPair, X25519_SERVER_ID,
    X25519Exchange, X25519LoginError,
};
use mcrs_minecraft_login_rsa::{EncryptedKeyExchange, RsaLoginError, RsaServerKey};
use mcrs_minecraft_network::Peer;
use mcrs_minecraft_protocol::login::{ClientboundApplyOptions, ClientboundKey, OptionFlags};
use mcrs_minecraft_protocol::login::{ServerboundKey, ServerboundOptionsApplied};
use mcrs_minecraft_protocol::login_26_3;
use mcrs_minecraft_protocol::{Bounded, KeyForm, Packet, SwitchMode, WritePacket};
use mcrs_minecraft_session::{HasJoinedClass, SessionCall};

use mcrs_minecraft_text::Text;
use tokio::sync::oneshot;
use tokio::sync::oneshot::error::TryRecvError;

use crate::admission_request::request_auth;
use crate::has_joined_stage::{HasJoinedAnswer, HasJoinedInput, HasJoinedJob, HasJoinedStage};
use crate::login_clock::elapsed;
use crate::login_settings::LoginSettings;
use crate::singleplayer_profile::{claims_host, hello_profile, unverified_reason};
use mcrs_minecraft_engine_bus::DisconnectCause;
use mcrs_minecraft_engine_tick::BirthClock;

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

#[derive(Resource)]
pub(crate) struct HasJoinedLink(Link<HasJoinedStage>);

impl HasJoinedLink {
    pub(crate) fn new(limit: usize, session: SessionCall, wake: flume::Sender<()>) -> Self {
        Self(Link::new_with_wake(
            HasJoinedStage::new(limit, session),
            Placement::Thread,
            wake,
        ))
    }
}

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
    work: KeyWork,
    name: String,
}

struct KeyWork {
    outcome: oneshot::Receiver<Result<EstablishedKeys, KeyFailure>>,
    _task: Task<()>,
}

#[derive(EntityEvent)]
pub(crate) struct KeyTaskFinished {
    #[event_target]
    connection: Entity,
    name: String,
    outcome: Option<Result<EstablishedKeys, KeyFailure>>,
}

#[derive(EntityEvent)]
pub(crate) struct HasJoinedFinished {
    #[event_target]
    connection: Entity,
    class: Option<HasJoinedClass>,
}

#[derive(Component)]
pub(crate) struct HasJoinedPending {
    name: String,
    deferred_keys: Option<StreamKeyPair>,
}

struct Release {
    profile: GameProfile,
    keys: StreamKeyPair,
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

#[derive(SystemParam)]
pub(crate) struct OnlineStart<'w> {
    settings: Res<'w, LoginSettings>,
    keys: Option<ResMut<'w, OnlineKeys>>,
    clock: Res<'w, BirthClock>,
}

impl OnlineStart<'_> {
    pub(crate) fn required(&self, owner: Option<&WorldHost>, name: &str, peer: Peer) -> bool {
        self.settings.online_mode && !owner.is_some_and(|owner| claims_host(owner, name, peer))
    }

    pub(crate) fn begin(
        &mut self,
        con: &mut ServerSideConnection,
        name: &str,
    ) -> Result<(OnlineLogin, AwaitingKey), Text> {
        let Some(keys) = self.keys.as_deref_mut() else {
            return Err(internal_exception("the server has no login keys"));
        };
        let version = con.raw.profile();
        let mut rng = rand::rng();
        let exchange = match version.key_form() {
            KeyForm::X25519 => {
                let protocol = u32::try_from(version.protocol())
                    .map_err(|_| internal_exception("the protocol version is negative"))?;
                let exchange = X25519Exchange::begin(
                    &mut keys.rotating,
                    &mut rng,
                    elapsed(*self.clock),
                    self.settings.key_rotation_period,
                    protocol,
                    name,
                );
                let data = exchange.key_data();
                con.raw
                    .writer(&mut ConnectionBuffers::default())
                    .write_packet(&ClientboundKey {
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
                con.raw
                    .writer(&mut ConnectionBuffers::default())
                    .write_packet(&login_26_3::ClientboundHello {
                        server_id: Bounded(RSA_SERVER_ID),
                        public_key: rsa.public_der(),
                        verify_token: &data.challenge,
                        authenticate: true,
                    });
                con.raw.hold_inbound_after(login_26_3::ServerboundKey::ID);
                KeyExchange::Rsa(exchange)
            }
        };
        con.raw.send_written();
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
    wake: &TickWake,
    work: impl FnOnce() -> Result<EstablishedKeys, KeyFailure> + Send + 'static,
) -> Option<KeyWork> {
    let pool = AsyncComputeTaskPool::try_get()?;
    let wake = wake.pre_game_waker();
    let (sender, outcome) = oneshot::channel();
    let task = pool.spawn(async move {
        let _ = sender.send(work());
        let _ = wake.try_send(());
    });
    Some(KeyWork {
        outcome,
        _task: task,
    })
}

fn take_exchange(awaiting: Option<&mut AwaitingKey>) -> Option<(KeyExchange, String)> {
    let awaiting = awaiting?;
    let exchange = awaiting.exchange.take()?;
    Some((exchange, mem::take(&mut awaiting.name)))
}

fn start_key_task(
    mut commands: Commands,
    connection: Entity,
    con: &mut ServerSideConnection,
    name: String,
    work: Option<KeyWork>,
) {
    let Some(work) = work else {
        let reason = internal_exception("no task pool for the key exchange");
        con.kick(
            commands.entity(connection),
            DisconnectCause::Internal,
            reason,
        );
        return;
    };
    commands
        .entity(connection)
        .try_remove::<AwaitingKey>()
        .try_insert(KeyTask { work, name });
}

fn unexpected_packet(
    mut commands: Commands,
    connection: Entity,
    con: &mut ServerSideConnection,
    packet: &str,
) {
    tracing::info!(packet, "login refused: packet in the wrong state");
    let reason = internal_exception(format_args!("unexpected {packet}"));
    con.kick(
        commands.entity(connection),
        DisconnectCause::UnexpectedPacket,
        reason,
    );
}

pub(crate) fn handle_key_packet(
    event: On<Received<ServerboundKey<'static>>>,
    mut logins: Query<(&mut ServerSideConnection, Option<&mut AwaitingKey>)>,
    wake: Res<TickWake>,
    mut commands: Commands,
) {
    let connection = event.entity;
    let (Ok((mut con, awaiting)), Some(packet)) = (logins.get_mut(connection), event.packet())
    else {
        return;
    };
    let Some((KeyExchange::X25519(exchange), name)) = take_exchange(awaiting.map(Mut::into_inner))
    else {
        unexpected_packet(commands.reborrow(), connection, &mut con, "key");
        return;
    };
    let client_key = packet.client_key.0.to_vec();
    let signature = packet.signature;
    let work = spawn_key_task(&wake, move || {
        exchange
            .finish(&client_key, &signature)
            .map_err(KeyFailure::X25519)
    });
    start_key_task(commands.reborrow(), connection, &mut con, name, work);
}

pub(crate) fn handle_key_packet_26_3(
    event: On<Received<login_26_3::ServerboundKey<'static>>>,
    mut logins: Query<(&mut ServerSideConnection, Option<&mut AwaitingKey>)>,
    keys: Option<Res<OnlineKeys>>,
    wake: Res<TickWake>,
    mut commands: Commands,
) {
    let connection = event.entity;
    let (Ok((mut con, awaiting)), Some(packet)) = (logins.get_mut(connection), event.packet())
    else {
        return;
    };
    let rsa = keys.and_then(|keys| keys.rsa.clone());
    let (Some((KeyExchange::Rsa(exchange), name)), Some(rsa)) =
        (take_exchange(awaiting.map(Mut::into_inner)), rsa)
    else {
        unexpected_packet(commands.reborrow(), connection, &mut con, "key");
        return;
    };
    let encrypted = EncryptedKeyExchange {
        secret: packet.shared_secret.to_vec(),
        challenge: packet.verify_token.to_vec(),
    };
    let work = spawn_key_task(&wake, move || {
        exchange
            .finish(&rsa, &mut rand::rng(), &encrypted)
            .map_err(KeyFailure::Rsa)
    });
    start_key_task(commands.reborrow(), connection, &mut con, name, work);
}

pub(crate) fn finish_key_tasks(mut logins: Query<(Entity, &mut KeyTask)>, mut commands: Commands) {
    for (connection, mut key_task) in &mut logins {
        let outcome = match key_task.work.outcome.try_recv() {
            Ok(outcome) => Some(outcome),
            Err(TryRecvError::Empty) => continue,
            Err(TryRecvError::Closed) => None,
        };
        let name = mem::take(&mut key_task.name);
        commands.entity(connection).try_remove::<KeyTask>();
        commands.trigger(KeyTaskFinished {
            connection,
            name,
            outcome,
        });
    }
}

pub(crate) fn complete_key_exchange(
    mut finished: On<KeyTaskFinished>,
    mut logins: Query<&mut ServerSideConnection>,
    settings: Res<LoginSettings>,
    mut link: ResMut<HasJoinedLink>,
    mut commands: Commands,
) {
    let connection = finished.connection;
    let name = mem::take(&mut finished.event_mut().name);
    let (Some(outcome), Ok(mut con)) = (
        finished.event_mut().outcome.take(),
        logins.get_mut(connection),
    ) else {
        return;
    };
    let established = match outcome {
        Ok(established) => established,
        Err(failure) => {
            tracing::info!(%failure, "login refused: key exchange");
            if let KeyFailure::Rsa(RsaLoginError::ChallengeMismatch { secret }) = &failure {
                let keys = StreamKeyPair::shared_secret(*secret.as_bytes());
                con.raw.switch_cipher_outbound(keys.outbound);
            }
            con.kick(
                commands.entity(connection),
                DisconnectCause::KeyExchange,
                internal_exception(KEY_EXCHANGE_FAILED),
            );
            return;
        }
    };
    let deferred_keys = match con.raw.profile().switch_mode() {
        SwitchMode::Immediate => {
            con.raw.switch_cipher_inbound(established.keys.inbound);
            con.raw.switch_cipher_outbound(established.keys.outbound);
            None
        }
        SwitchMode::Acknowledged => Some(established.keys),
    };
    let client_ip = settings
        .prevent_proxy_connections
        .then(|| con.peer().known_ip())
        .flatten();
    link.0.send(HasJoinedInput::Start(HasJoinedJob {
        connection,
        url: settings.has_joined_url.clone(),
        name: name.clone(),
        server_hash: established.server_hash,
        client_ip,
        call: settings.has_joined_call,
    }));
    commands.entity(connection).try_insert(HasJoinedPending {
        name,
        deferred_keys,
    });
}

fn authservers_down_reason() -> Text {
    Text::translate("multiplayer.disconnect.authservers_down", Vec::new())
}

pub(crate) fn cancel_has_joined_call(
    removed: On<Remove<ServerSideConnection>>,
    pending: Query<(), With<HasJoinedPending>>,
    link: Option<ResMut<HasJoinedLink>>,
) {
    let connection = removed.event().entity;
    if let (Some(mut link), Ok(())) = (link, pending.get(connection)) {
        link.0.send(HasJoinedInput::Cancel(connection));
    }
}

pub(crate) fn finish_has_joined_calls(mut link: ResMut<HasJoinedLink>, mut commands: Commands) {
    for HasJoinedAnswer { connection, class } in link.0.outputs() {
        commands.trigger(HasJoinedFinished {
            connection,
            class: Some(class),
        });
    }
}

pub(crate) fn complete_has_joined_call(
    mut finished: On<HasJoinedFinished>,
    mut calls: Query<(&mut HasJoinedPending, &mut ServerSideConnection)>,
    host: Option<Res<WorldHost>>,
    mut commands: Commands,
) {
    let connection = finished.connection;
    let (Some(class), Ok((mut call, mut con))) =
        (finished.event_mut().class.take(), calls.get_mut(connection))
    else {
        return;
    };
    commands.entity(connection).try_remove::<HasJoinedPending>();
    let name = mem::take(&mut call.name);
    let profile = match class {
        HasJoinedClass::Verified(verified) => GameProfile {
            id: verified.id,
            username: name,
            properties: verified.properties,
        },
        _ if host.is_some() => match hello_profile(&name, host.as_deref(), con.peer()) {
            Ok(profile) => profile,
            Err(reason) => {
                con.kick(
                    commands.entity(connection),
                    DisconnectCause::NotVerified,
                    reason,
                );
                return;
            }
        },
        HasJoinedClass::Unavailable => {
            tracing::info!(%name, "login refused: the session server is unavailable");
            con.kick(
                commands.entity(connection),
                DisconnectCause::SessionServerUnavailable,
                authservers_down_reason(),
            );
            return;
        }
        HasJoinedClass::NotVerified => {
            tracing::info!(%name, "login refused: the session server did not confirm the join");
            con.kick(
                commands.entity(connection),
                DisconnectCause::NotVerified,
                unverified_reason(),
            );
            return;
        }
    };
    let Some(keys) = call.deferred_keys.take() else {
        request_auth(commands.reborrow(), connection, profile);
        return;
    };
    con.raw
        .writer(&mut ConnectionBuffers::default())
        .write_packet(&ClientboundApplyOptions {
            options: OptionFlags::new().with_cipher(true),
        });
    con.raw.send_written();
    con.raw
        .switch_cipher_inbound_after(ServerboundOptionsApplied::ID, keys.inbound.clone());
    commands
        .entity(connection)
        .try_insert(AwaitingOptionsApplied(Some(Release { profile, keys })));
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
        unexpected_packet(commands.reborrow(), connection, &mut con, "options_applied");
        return;
    };
    con.raw.switch_cipher_outbound(keys.outbound);
    commands
        .entity(connection)
        .try_remove::<AwaitingOptionsApplied>();
    request_auth(commands.reborrow(), connection, profile);
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::thread;
    use std::time::{Duration, Instant};

    use bevy_app::{App, Update};
    use bevy_ecs::entity::Entity;
    use mcrs_minecraft_protocol::uuid::Uuid;
    use mcrs_minecraft_session::{HasJoinedRequest, VerifiedProfile};

    use super::*;
    use crate::has_joined_stage::HasJoinedCall;
    use mcrs_minecraft_engine_connection::server_side_connection_event::Auth;

    static RUNNING: AtomicUsize = AtomicUsize::new(0);
    static HIGHEST: AtomicUsize = AtomicUsize::new(0);
    static ENTERED: AtomicUsize = AtomicUsize::new(0);
    static OPEN: AtomicBool = AtomicBool::new(false);
    static CANCELLED_STARTED: AtomicBool = AtomicBool::new(false);

    fn wait_until(condition: impl Fn() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while !condition() && Instant::now() < deadline {
            thread::yield_now();
        }
    }

    fn verified() -> HasJoinedClass {
        HasJoinedClass::Verified(VerifiedProfile {
            id: Uuid::nil(),
            properties: Vec::new(),
        })
    }

    fn slow_verified(_session: &SessionCall, _request: &HasJoinedRequest<'_>) -> HasJoinedClass {
        let now = RUNNING.fetch_add(1, Ordering::SeqCst) + 1;
        HIGHEST.fetch_max(now, Ordering::SeqCst);
        ENTERED.fetch_add(1, Ordering::SeqCst);
        wait_until(|| ENTERED.load(Ordering::SeqCst) >= 2);
        RUNNING.fetch_sub(1, Ordering::SeqCst);
        verified()
    }

    fn held_until_open(_session: &SessionCall, _request: &HasJoinedRequest<'_>) -> HasJoinedClass {
        wait_until(|| OPEN.load(Ordering::SeqCst));
        verified()
    }

    fn cancelled_start(_session: &SessionCall, _request: &HasJoinedRequest<'_>) -> HasJoinedClass {
        CANCELLED_STARTED.store(true, Ordering::SeqCst);
        verified()
    }

    fn instant_verified(_session: &SessionCall, _request: &HasJoinedRequest<'_>) -> HasJoinedClass {
        verified()
    }

    fn job(connection: Entity, call: HasJoinedCall) -> HasJoinedJob {
        HasJoinedJob {
            connection,
            url: String::new(),
            name: "Steve".to_owned(),
            server_hash: String::new(),
            client_ip: None,
            call,
        }
    }

    fn wait_for_answers(link: &mut HasJoinedLink, count: usize) -> usize {
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut answered = 0;
        while answered < count && Instant::now() < deadline {
            answered += link.0.outputs().count();
            thread::sleep(Duration::from_millis(2));
        }
        answered
    }

    #[test]
    fn running_calls_never_exceed_the_cap() {
        let mut link =
            HasJoinedLink::new(2, SessionCall::new(), TickWake::default().pre_game_waker());
        for index in 0..6 {
            link.0.send(HasJoinedInput::Start(job(
                Entity::from_raw_u32(index).unwrap(),
                slow_verified,
            )));
        }
        assert_eq!(wait_for_answers(&mut link, 6), 6);
        assert_eq!(HIGHEST.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn a_cancelled_waiting_job_never_starts() {
        let mut link =
            HasJoinedLink::new(1, SessionCall::new(), TickWake::default().pre_game_waker());
        let running = Entity::from_raw_u32(1).unwrap();
        let cancelled = Entity::from_raw_u32(2).unwrap();
        let sentinel = Entity::from_raw_u32(3).unwrap();
        link.0
            .send(HasJoinedInput::Start(job(running, held_until_open)));
        link.0
            .send(HasJoinedInput::Start(job(cancelled, cancelled_start)));
        link.0.send(HasJoinedInput::Cancel(cancelled));
        link.0
            .send(HasJoinedInput::Start(job(sentinel, instant_verified)));
        OPEN.store(true, Ordering::SeqCst);
        assert_eq!(wait_for_answers(&mut link, 2), 2);
        assert!(
            !CANCELLED_STARTED.load(Ordering::SeqCst),
            "the cancelled job was waiting behind the running one and must be skipped"
        );
    }

    #[derive(Resource, Default)]
    struct Finished(usize);

    #[derive(Resource, Default)]
    struct Admissions(usize);

    #[test]
    fn an_answer_for_a_closed_connection_has_no_effect() {
        let mut app = App::new();
        app.insert_resource(HasJoinedLink::new(
            1,
            SessionCall::new(),
            TickWake::default().pre_game_waker(),
        ));
        app.init_resource::<Finished>();
        app.init_resource::<Admissions>();
        app.add_systems(Update, finish_has_joined_calls);
        app.add_observer(complete_has_joined_call);
        app.add_observer(|_: On<HasJoinedFinished>, mut finished: ResMut<Finished>| {
            finished.0 += 1;
        });
        app.add_observer(|_: On<Auth>, mut admissions: ResMut<Admissions>| {
            admissions.0 += 1;
        });
        let closed = app.world_mut().spawn_empty().id();
        app.world_mut().despawn(closed);
        app.world_mut()
            .resource_mut::<HasJoinedLink>()
            .0
            .send(HasJoinedInput::Start(job(closed, instant_verified)));
        let deadline = Instant::now() + Duration::from_secs(10);
        while app.world().resource::<Finished>().0 == 0 && Instant::now() < deadline {
            app.update();
            thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(app.world().resource::<Finished>().0, 1);
        assert_eq!(app.world().resource::<Admissions>().0, 0);
    }
}
