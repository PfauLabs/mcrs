use crate::configuration::{HoldsVanillaPack, RegistriesReceived};
use crate::connection::{ClientConnection, ClientPlayTable, DeferredRows, client_dispatcher};
use crate::connection_end::{ConnectionEnd, close_connection_later, configuration_end};
use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::{Message, MessageReader};
use bevy_ecs::prelude::{Commands, Query, Res, With};
use bevy_ecs::resource::Resource;
use bevy_ecs::system::Populated;
use mcrs_minecraft_core::VERSION;
use mcrs_minecraft_network::JoinError;
use mcrs_minecraft_network::join::{AccessToken, Configuration, Join, Joined, OnlineLogin};
use mcrs_minecraft_network::packet_io::PacketIo;
use mcrs_minecraft_profile::offline_player_uuid;
use mcrs_minecraft_protocol::ConnectionState;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_text::Text;
use std::future::{Future, poll_fn};
use std::net::SocketAddr;
use std::pin::pin;
use std::task::Poll;
#[cfg(not(target_family = "wasm"))]
use tokio::runtime::Runtime;
use tokio::sync::oneshot;

#[cfg(not(target_family = "wasm"))]
pub type ServerAddress = SocketAddr;
#[cfg(target_family = "wasm")]
pub type ServerAddress = mcrs_minecraft_network::browser::WebTransportTarget;

#[derive(Resource, Clone, Debug)]
pub struct ClientAccount {
    pub profile_id: Uuid,
    pub access_token: AccessToken,
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct SentViewDistance(pub u8);

#[cfg(not(target_family = "wasm"))]
#[derive(Resource)]
pub(crate) struct ClientRuntime(pub(crate) Runtime);

#[derive(Message, Clone, Debug)]
pub struct JoinRequest {
    pub server: ServerAddress,
    pub username: String,
    pub profile_id: Option<Uuid>,
    pub view_distance: u8,
}

#[derive(Message, Clone, Copy, Debug, Default)]
pub struct LeaveRequest;

#[derive(Message, Clone, Copy, Debug, Default)]
pub struct CancelJoin;

#[derive(Component, Debug)]
pub struct ClientSession;

type JoinOutcome = Result<Joined, ConnectionEnd>;

#[derive(Component)]
pub(crate) struct PendingJoin {
    pub(crate) joined: oneshot::Receiver<JoinOutcome>,
    pub(crate) view_distance: u8,
}

pub(crate) fn leave_sessions(sessions: Query<Entity, With<ClientSession>>, mut commands: Commands) {
    for session in &sessions {
        close_connection_later(commands.reborrow(), session, ConnectionEnd::Left);
    }
}

pub(crate) fn cancel_joins(pending: Query<Entity, With<PendingJoin>>, mut commands: Commands) {
    for join in &pending {
        commands.entity(join).despawn();
    }
}

pub(crate) fn start_joins(
    mut requests: MessageReader<JoinRequest>,
    holds_vanilla: Option<Res<HoldsVanillaPack>>,
    account: Option<Res<ClientAccount>>,
    #[cfg(not(target_family = "wasm"))] runtime: Res<ClientRuntime>,
    pending: Query<Entity, With<PendingJoin>>,
    mut commands: Commands,
) {
    if let Some(request) = requests.read().last() {
        for earlier in &pending {
            commands.entity(earlier).despawn();
        }
        #[cfg_attr(
            not(target_family = "wasm"),
            expect(
                clippy::clone_on_copy,
                reason = "ServerAddress is Copy only on native; the browser's WebTransportTarget is not"
            )
        )]
        let server = request.server.clone();
        #[cfg(not(target_family = "wasm"))]
        let (server_address, server_port, remote_addr) =
            (server.ip().to_string(), server.port(), server);
        #[cfg(target_family = "wasm")]
        let ((server_address, server_port), remote_addr) =
            (server.host_and_port(), SocketAddr::from(([0, 0, 0, 0], 0)));
        let join = Join {
            server_address,
            server_port,
            remote_addr,
            username: request.username.clone(),
            profile_id: request
                .profile_id
                .or_else(|| account.as_ref().map(|account| account.profile_id))
                .unwrap_or_else(|| offline_player_uuid(&request.username)),
            protocol_version: VERSION.protocol_version,
            view_distance: request.view_distance,
            holds_vanilla_pack: holds_vanilla.is_some(),
            online: OnlineLogin {
                access_token: account.map(|account| account.access_token.clone()),
                ..OnlineLogin::default()
            },
        };
        let (send, joined) = oneshot::channel();
        let joining = async move {
            let mut send = send;
            let mut joining = pin!(connect_and_join(server, join));
            let outcome = poll_fn(|cx| {
                if send.poll_closed(cx).is_ready() {
                    return Poll::Ready(None);
                }
                joining.as_mut().poll(cx).map(Some)
            })
            .await;
            if let Some(outcome) = outcome {
                let _ = send.send(outcome.map_err(join_end));
            }
        };
        #[cfg(not(target_family = "wasm"))]
        runtime.0.spawn(joining);
        #[cfg(target_family = "wasm")]
        wasm_bindgen_futures::spawn_local(joining);
        commands.spawn((
            ClientSession,
            PendingJoin {
                joined,
                view_distance: request.view_distance,
            },
        ));
    }
}

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::alloc_in_tick,
        reason = "the allocations happen only when a join completes or fails"
    )
)]
#[cfg_attr(mcrs_lint, mcrs::alloc_sites(8))]
pub(crate) fn collect_joins(
    mut pending: Populated<(Entity, &mut PendingJoin)>,
    play: Option<Res<ClientPlayTable>>,
    deferred: Option<Res<DeferredRows>>,
    mut commands: Commands,
) {
    for (session, mut join) in &mut pending {
        let outcome = match join.joined.try_recv() {
            Ok(outcome) => outcome,
            Err(oneshot::error::TryRecvError::Empty) => continue,
            Err(oneshot::error::TryRecvError::Closed) => Err(ConnectionEnd::JoinFailed(
                Text::text("the join stopped without an outcome"),
            )),
        };
        let Joined {
            connection,
            profile,
            configuration,
        } = match outcome {
            Ok(joined) => joined,
            Err(end) => {
                close_connection_later(commands.reborrow(), session, end);
                continue;
            }
        };
        commands.entity(session).remove::<PendingJoin>().insert((
            ClientConnection::new(
                connection,
                Some(ConnectionState::Configuration),
                client_dispatcher(play.as_deref(), deferred.as_deref()),
            ),
            ConnectionState::Configuration,
            profile,
            Configuration::default(),
            SentViewDistance(join.view_distance),
        ));
        commands.trigger(RegistriesReceived {
            entity: session,
            configuration,
        });
    }
}

fn join_end(error: JoinError) -> ConnectionEnd {
    match error {
        JoinError::Refused(reason) => ConnectionEnd::JoinFailed(reason),
        JoinError::Kicked(reason) => ConnectionEnd::Kicked(reason),
        JoinError::Configuration(error) => configuration_end(error),
        error => ConnectionEnd::JoinFailed(Text::text(error.to_string())),
    }
}

async fn connect_and_join(server: ServerAddress, join: Join) -> Result<Joined, JoinError> {
    #[cfg(not(target_family = "wasm"))]
    let io = PacketIo::connect(server).await?;
    #[cfg(target_family = "wasm")]
    let io = PacketIo::new(mcrs_minecraft_network::browser::connect(&server).await?);
    mcrs_minecraft_network::join::configure(io, join).await
}
