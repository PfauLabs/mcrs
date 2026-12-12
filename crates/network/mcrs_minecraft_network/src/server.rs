use crate::connect::AcceptSettings;
use crate::inbound_rate::{InboundPacketRate, InboundRateLimit};
use crate::intent::{IntentSettings, StatusPlayers, StatusSettings, status_frame};
use crate::metrics::{BridgeTelemetry, Malformed, PacketDispatcher};
use crate::{ConnectionState, NetworkSet, RawConnection};
use crate::{connect, lan, webtransport};
use base64::engine::general_purpose::STANDARD;
use bevy_app::{App, AppExit, FixedPreUpdate, Plugin, PostStartup, Update};
use bevy_ecs::change_detection::{DetectChanges, ResMut};
use bevy_ecs::entity::Entity;
use bevy_ecs::prelude::{Commands, Component};
use bevy_ecs::resource::Resource;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::system::{Populated, Res};
use bevy_ecs::world::{Mut, World};
use bytes::Bytes;
use mcrs_minecraft_nbt::NbtBudget;
use mcrs_minecraft_protocol::packets::login::clientbound::ClientboundLoginDisconnect;
use mcrs_minecraft_protocol::packets::{configuration, game};
use mcrs_minecraft_protocol::{Bounded, Encode, Packet, WritePacket};
use mcrs_minecraft_text::Text;
use socket2::{Domain, Protocol, Socket, Type};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, SocketAddrV4};
use std::time::{Duration, Instant};
use tokio::runtime::{Handle, Runtime};
use tokio::sync::mpsc::{Receiver, channel};
use tokio::sync::watch;
use tracing::{info, warn};

pub struct NetworkPlugin {
    pub address: SocketAddr,
    pub announce_on_lan: bool,
    pub max_players: u32,
    pub motd: String,
    pub favicon: Option<String>,
    pub accepts_transfers: bool,
    pub hide_online_players: bool,
    pub enable_status: bool,
    pub send_buffer_bytes: usize,
    pub accept_backlog: u32,
    pub rate_limit: InboundRateLimit,
    pub nbt_budget: NbtBudget,
    pub per_ip_accept_limit: bool,
    pub proxy_upstreams: Vec<IpAddr>,
}

const SERVER_ICON: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../assets/mcrs/server-icon.png"
));

#[must_use]
pub fn default_favicon() -> String {
    use base64::Engine;
    format!("data:image/png;base64,{}", STANDARD.encode(SERVER_ICON))
}

impl Default for NetworkPlugin {
    fn default() -> Self {
        Self {
            address: SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 25565).into(),
            announce_on_lan: true,
            max_players: 20,
            motd: "mcrs Server".to_owned(),
            favicon: Some(default_favicon()),
            accepts_transfers: false,
            hide_online_players: false,
            enable_status: true,
            send_buffer_bytes: 512 * 1024,
            accept_backlog: 1024,
            rate_limit: InboundRateLimit::default(),
            nbt_budget: NbtBudget::default(),
            per_ip_accept_limit: true,
            proxy_upstreams: Vec::new(),
        }
    }
}

#[derive(Resource, Clone, Copy, Debug)]
pub struct BoundAddress(pub SocketAddr);

#[derive(Resource, Clone, Copy, Debug)]
pub struct WebTransportEndpoint {
    pub address: SocketAddr,
    pub certificate_hash: [u8; 32],
}

#[derive(Resource)]
pub struct NetworkRuntime(Runtime);

impl NetworkRuntime {
    #[must_use]
    pub fn handle(&self) -> &Handle {
        self.0.handle()
    }
}

#[derive(Resource)]
pub struct StatusPublisher {
    sender: watch::Sender<Bytes>,
    players: StatusPlayers,
    settings: StatusSettings,
}

impl StatusPublisher {
    pub fn publish(&mut self, players: StatusPlayers) {
        self.players = players;
    }
}

#[derive(Resource)]
struct StatusClock {
    built_at: Instant,
}

const STATUS_PERIOD: Duration = Duration::from_secs(5);
impl WebTransportEndpoint {
    pub fn certificate_hash_hex(&self) -> String {
        self.certificate_hash
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect()
    }
}

impl Plugin for NetworkPlugin {
    fn build(&self, app: &mut App) {
        if let Err(error) = build_plugin(app, self) {
            tracing::error!("the network did not start: {error:#}");
            app.world_mut().write_message(AppExit::error());
        }
    }
}

fn bind_listener(address: SocketAddr, backlog: u32) -> std::io::Result<std::net::TcpListener> {
    let socket = Socket::new(
        Domain::for_address(address),
        Type::STREAM,
        Some(Protocol::TCP),
    )?;
    #[cfg(unix)]
    socket.set_reuse_address(true)?;
    socket.bind(&address.into())?;
    socket.listen(i32::try_from(backlog).unwrap_or(i32::MAX))?;
    socket.set_nonblocking(true)?;
    Ok(socket.into())
}

fn build_plugin(app: &mut App, plugin: &NetworkPlugin) -> anyhow::Result<()> {
    let address = plugin.address;
    let announce_on_lan = plugin.announce_on_lan;
    let runtime = Runtime::new()?;
    let tokio_handle = runtime.handle().clone();

    let std_listener = bind_listener(address, plugin.accept_backlog)?;
    let bound = std_listener.local_addr()?;
    let listener = {
        let _guard = tokio_handle.enter();
        tokio::net::TcpListener::from_std(std_listener)?
    };

    let (new_sessions_send, new_sessions_recv) = channel(128);
    let (status_send, status_recv) = tokio::sync::watch::channel(Bytes::new());

    let status = StatusSettings {
        max_players: plugin.max_players,
        motd: plugin.motd.clone(),
        favicon: plugin.favicon.clone(),
        hide_online_players: plugin.hide_online_players,
    };
    let intent = IntentSettings {
        enable_status: plugin.enable_status,
        accepts_transfers: plugin.accepts_transfers,
        status: status_recv,
        connections: new_sessions_send.clone(),
    };
    let mut accept = Some(AcceptSettings {
        per_ip_limit: plugin.per_ip_accept_limit,
        send_buffer_bytes: plugin.send_buffer_bytes,
        proxy_upstreams: plugin
            .proxy_upstreams
            .iter()
            .map(IpAddr::to_canonical)
            .collect(),
    });
    status_send.send_replace(status_frame(&StatusPlayers::default(), &status)?);

    app.insert_resource(NetworkRuntime(runtime));
    app.insert_resource(BoundAddress(bound));
    app.insert_resource(plugin.rate_limit);
    insert_status(app, status_send, status);

    let mut webtransport_endpoint = {
        let _guard = tokio_handle.enter();
        let (endpoint, bound, certificate_hash) = webtransport::bind(address)?;
        app.insert_resource(WebTransportEndpoint {
            address: bound,
            certificate_hash,
        });
        Some(endpoint)
    };

    let motd = plugin.motd.clone();
    let mut listener = Some(listener);
    let start_accept_loop = move || {
        let _guard = tokio_handle.enter();
        if let Some(endpoint) = webtransport_endpoint.take() {
            tokio::spawn(webtransport::start_accept_loop(intent.clone(), endpoint));
        }
        let (Some(listener), Some(accept)) = (listener.take(), accept.take()) else {
            return;
        };
        match lan::announce_port(bound, announce_on_lan) {
            Ok(port) => {
                let started = lan::start(
                    lan::source_address(bound),
                    lan::GROUP.into(),
                    lan::INTERVAL,
                    motd.clone(),
                    port,
                    new_sessions_send.clone(),
                );
                if let Err(error) = started {
                    warn!("LAN announcement not started: {error}");
                }
            }
            Err(lan::Unannounced::NoIpv4) => info!(
                "LAN announcement not started: the server listens on {bound}, which accepts no \
                 IPv4, and a LAN client joins the IPv4 address the announcement comes from"
            ),
            Err(lan::Unannounced::Off | lan::Unannounced::Loopback) => {}
        }
        tokio::spawn(connect::start_accept_loop(accept, intent.clone(), listener));
    };
    app.add_systems(PostStartup, start_accept_loop);
    add_connection_spawner(app, new_sessions_recv);
    app.world_mut()
        .get_resource_or_insert_with(PacketDispatcher::serverbound)
        .set_nbt_budget(plugin.nbt_budget);
    app.init_resource::<BridgeTelemetry>();
    app.add_systems(Update, run_event_loop);

    Ok(())
}

#[derive(Resource)]
struct NewConnections(Receiver<Box<RawConnection>>);

fn add_connection_spawner(app: &mut App, new_sessions_recv: Receiver<Box<RawConnection>>) {
    app.insert_resource(NewConnections(new_sessions_recv));
    app.configure_sets(FixedPreUpdate, NetworkSet::SpawnConnections);
    app.add_systems(
        FixedPreUpdate,
        spawn_new_raw_connections
            .run_if(connections_pending)
            .in_set(NetworkSet::SpawnConnections),
    );
}

fn connections_pending(new: Res<NewConnections>) -> bool {
    !new.0.is_empty()
}

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::exclusive_system,
        reason = "spawns the accepted connections at once, so the systems later in `FixedPreUpdate` see them in the same tick"
    )
)]
fn spawn_new_raw_connections(world: &mut World) {
    world.try_resource_scope(|world, mut new: Mut<NewConnections>| {
        for _ in 0..new.0.len() {
            match new.0.try_recv() {
                Ok(session) => world.spawn((
                    ServerSideConnection { raw: session },
                    ConnectionState::Login,
                )),
                Err(_) => break,
            };
        }
    });
}

fn insert_status(app: &mut App, sender: watch::Sender<Bytes>, settings: StatusSettings) {
    app.insert_resource(StatusPublisher {
        sender,
        players: StatusPlayers::default(),
        settings,
    });
    app.insert_resource(StatusClock {
        built_at: Instant::now(),
    });
    app.add_systems(
        Update,
        refresh_status
            .run_if(status_due)
            .in_set(NetworkSet::RefreshStatus),
    );
}

#[cfg_attr(mcrs_lint, mcrs::event_condition)]
fn status_due(publisher: Res<StatusPublisher>, clock: Res<StatusClock>) -> bool {
    publisher.is_changed() || clock.built_at.elapsed() >= STATUS_PERIOD
}

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::blocking_in_system,
        mcrs::missed_set_if_neq,
        reason = "the status period counts wall-clock time for the server list, and each refresh stores a new instant"
    )
)]
fn refresh_status(publisher: Res<StatusPublisher>, mut clock: ResMut<StatusClock>) {
    clock.built_at = Instant::now();
    match status_frame(&publisher.players, &publisher.settings) {
        Ok(frame) => {
            publisher.sender.send_replace(frame);
        }
        Err(error) => warn!("the status response was not rebuilt: {error:#}"),
    }
}

pub const PRE_GAME_FRAMES_PER_PASS: usize = 16;

#[cfg_attr(
    feature = "telemetry-tracy",
    tracing::instrument(name = "network::process_received_packet", skip_all)
)]
#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::blocking_in_system,
        reason = "the hand-off stamp measures wall-clock time for the stalled-writer check, which must not depend on the game clock"
    )
)]
#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::alloc_in_tick,
        reason = "the sites build the disconnect text of a malformed packet, so a tick allocates only when a peer sends one and then drops its connection"
    )
)]
#[cfg_attr(mcrs_lint, mcrs::alloc_sites(19))]
pub fn run_event_loop(
    mut query: Populated<(
        Entity,
        &mut ServerSideConnection,
        &mut InboundPacketRate,
        &ConnectionState,
    )>,
    rate_limit: Option<Res<InboundRateLimit>>,
    mut commands: Commands,
    mut dispatcher: ResMut<PacketDispatcher>,
    mut telemetry: ResMut<BridgeTelemetry>,
) {
    let rate_limit = rate_limit.as_deref().copied().unwrap_or_default();
    for (entity, mut conn, mut rate, &state) in &mut query {
        if state == ConnectionState::Game {
            continue;
        }
        for _ in 0..PRE_GAME_FRAMES_PER_PASS {
            match conn.raw.try_recv() {
                Ok(Some(pkt)) => {
                    if !rate.count(pkt.timestamp, rate_limit) {
                        conn.disconnect(state, InboundRateLimit::reason()).ok();
                        commands.entity(entity).remove::<ServerSideConnection>();
                        telemetry.kick_flood_total += 1;
                        break;
                    }
                    match dispatcher.dispatch_for(
                        conn.raw.login_version(),
                        state,
                        pkt.id,
                        &pkt.payload,
                    ) {
                        Ok(Some(trigger)) => trigger.raise_arrived(
                            commands.reborrow(),
                            entity,
                            pkt.payload,
                            pkt.timestamp,
                        ),
                        Ok(None) => {}
                        Err(malformed) => {
                            conn.reject(state, &malformed);
                            commands.entity(entity).remove::<ServerSideConnection>();
                            break;
                        }
                    }
                    if dispatcher.ends_state(state, pkt.id) {
                        break;
                    }
                }
                Ok(None) => break,
                Err(e) => {
                    warn!("disconnecting client: {e}");
                    commands.entity(entity).despawn();
                    break;
                }
            }
        }
    }
}

#[derive(Component)]
#[require(InboundPacketRate)]
pub struct ServerSideConnection {
    pub raw: Box<RawConnection>,
}

impl ServerSideConnection {
    pub fn remote_addr(&self) -> SocketAddr {
        self.raw.remote_addr
    }

    pub fn disconnect(&mut self, state: ConnectionState, reason: Text) -> anyhow::Result<()> {
        if self.raw.awaits_login_acknowledgement() {
            return Ok(());
        }
        match state {
            ConnectionState::Login => {
                let reason = serde_json::to_string(&reason)?;
                self.raw.append(&ClientboundLoginDisconnect {
                    reason: Bounded(&reason),
                })?;
            }
            ConnectionState::Configuration => self
                .raw
                .append(&configuration::clientbound::ClientboundDisconnect { reason })?,
            ConnectionState::Game => {
                self.raw.fence();
                self.raw
                    .append(&game::clientbound::ClientboundDisconnect { reason })?;
            }
            ConnectionState::Handshaking | ConnectionState::Status => return Ok(()),
        }
        self.raw.send_written();
        Ok(())
    }

    pub fn reject(&mut self, state: ConnectionState, malformed: &Malformed) {
        if let Some(line) = &malformed.log {
            warn!("{line}");
        }
        if let Err(error) = self.disconnect(state, malformed.reason()) {
            warn!("a disconnect could not be encoded: {error:#}");
        }
    }
}

impl WritePacket for ServerSideConnection {
    fn write_packet_fallible<P>(&mut self, packet: &P) -> anyhow::Result<()>
    where
        P: Encode + Packet,
    {
        self.raw.write_packet_fallible(packet)
    }
}

impl Drop for ServerSideConnection {
    fn drop(&mut self) {
        let _ = self.raw.flush();
    }
}
