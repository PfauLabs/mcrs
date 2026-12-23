use crate::accept::{self, AcceptSettings};
use crate::accept_outcome::AcceptOutcomes;
use crate::bungeecord::BungeeCordTrust;
use crate::forwarding::Forwarding;
use crate::intent::{AcceptedConnection, DisconnectTexts, IntentSettings};
use crate::listen_error::ListenError;
use crate::status::{StatusFrames, StatusPlayers, StatusSettings};
use crate::upstream::Upstream;
use crate::webtransport::WebTransportListening;
use crate::{lan, webtransport};
use bytes::Bytes;
use mcrs_minecraft_network::{ConnectionPackets, KeepAliveSource};
use mcrs_minecraft_protocol::frame::TransformSelector;
use socket2::{Domain, Protocol, Socket, Type};
use std::net::SocketAddr;
use tokio::net::TcpListener;
use tokio::runtime::Handle;
use tokio::sync::mpsc::{Receiver, Sender, channel};
use tokio::sync::watch;
use tracing::{info, warn};
use wtransport::Endpoint;
use wtransport::endpoint::endpoint_side::Server;

pub struct ListenSettings<S: TransformSelector> {
    pub address: SocketAddr,
    pub announce_on_lan: bool,
    pub max_players: u32,
    pub motd: String,
    pub favicon: Option<String>,
    pub accepts_transfers: bool,
    pub hide_online_players: bool,
    pub enable_status: bool,
    pub forwarding: Option<Forwarding>,
    pub upstreams: Vec<Upstream>,
    pub disconnect: DisconnectTexts,
    pub keep_alive: KeepAliveSource,
    pub selector: S,
    pub wake: Option<flume::Sender<()>>,
}

pub struct Listening<S: TransformSelector> {
    pub address: SocketAddr,
    pub webtransport: Option<WebTransportListening>,
    pub connections: Receiver<AcceptedConnection<S::Transform>>,
    pub status: StatusFrames,
    pub outcomes: watch::Receiver<AcceptOutcomes>,
    pub accept: PendingAccept<S>,
}

pub struct PendingAccept<S: TransformSelector> {
    runtime: Handle,
    listener: TcpListener,
    endpoint: Option<Endpoint<Server>>,
    accept: AcceptSettings,
    intent: IntentSettings<S>,
    bound: SocketAddr,
    announce_on_lan: bool,
    motd: String,
    outcomes: watch::Sender<AcceptOutcomes>,
    connections: Sender<AcceptedConnection<S::Transform>>,
}

impl<S: TransformSelector> PendingAccept<S> {
    pub fn start(self) {
        let _guard = self.runtime.enter();
        if let Some(endpoint) = self.endpoint {
            tokio::spawn(webtransport::start_accept_loop(
                self.intent.clone(),
                endpoint,
                self.outcomes.clone(),
            ));
        }
        let bound = self.bound;
        match lan::announce_port(bound, self.announce_on_lan) {
            Ok(port) => {
                let started = lan::start(
                    lan::source_address(bound),
                    lan::GROUP.into(),
                    lan::INTERVAL,
                    self.motd,
                    port,
                    self.connections,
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
        tokio::spawn(accept::start_accept_loop(
            self.accept,
            self.intent,
            self.listener,
            self.outcomes,
        ));
    }
}

fn bind_listener(address: SocketAddr) -> std::io::Result<std::net::TcpListener> {
    let socket = Socket::new(
        Domain::for_address(address),
        Type::STREAM,
        Some(Protocol::TCP),
    )?;
    #[cfg(unix)]
    socket.set_reuse_address(true)?;
    socket.bind(&address.into())?;
    socket.listen(accept::ACCEPT_BACKLOG)?;
    socket.set_nonblocking(true)?;
    Ok(socket.into())
}

pub fn listen<S: TransformSelector>(
    settings: ListenSettings<S>,
    runtime: &Handle,
) -> Result<Listening<S>, ListenError> {
    let std_listener = bind_listener(settings.address)?;
    let bound = std_listener.local_addr()?;
    let listener = {
        let _guard = runtime.enter();
        TcpListener::from_std(std_listener)?
    };

    let (connections_send, connections) = channel(128);
    let (outcomes_send, outcomes) = watch::channel(AcceptOutcomes::default());
    let (status_send, status_recv) = watch::channel(Bytes::new());

    let status = StatusFrames {
        sender: status_send,
        settings: StatusSettings {
            max_players: settings.max_players,
            motd: settings.motd.clone(),
            favicon: settings.favicon,
            hide_online_players: settings.hide_online_players,
        },
    };
    let accept = AcceptSettings {
        per_ip_limit: settings.forwarding.is_none(),
        upstreams: settings.upstreams,
    };
    let intent = IntentSettings {
        enable_status: settings.enable_status,
        accepts_transfers: settings.accepts_transfers,
        status: status_recv,
        connections: connections_send.clone(),
        own: ConnectionPackets {
            disconnect: settings.disconnect.bodies()?,
            keep_alive: settings.keep_alive,
        },
        selector: settings.selector,
        wake: settings.wake,
        bungeecord: match settings.forwarding {
            Some(Forwarding::BungeeCord(trust)) => Some(trust),
            Some(Forwarding::Velocity(_)) | None => None,
        },
    };
    status.publish(&StatusPlayers::default())?;

    let (endpoint, webtransport) = if intent.bungeecord.is_some() {
        (None, None)
    } else {
        let _guard = runtime.enter();
        let (endpoint, listening) = webtransport::bind(settings.address)?;
        (Some(endpoint), Some(listening))
    };
    if let Some(BungeeCordTrust::Unverified) = &intent.bungeecord {
        warn!(
            "BungeeCord forwarding is on without a token: any peer that reaches the TCP port \
             {bound} can join as any player, so a firewall must admit the proxy alone; the proxy \
             must have ip_forward on, because otherwise a client forges its identity through the \
             proxy"
        );
    }

    Ok(Listening {
        address: bound,
        webtransport,
        connections,
        status,
        outcomes,
        accept: PendingAccept {
            runtime: runtime.clone(),
            listener,
            endpoint,
            accept,
            intent,
            bound,
            announce_on_lan: settings.announce_on_lan,
            motd: settings.motd,
            connections: connections_send,
            outcomes: outcomes_send,
        },
    })
}
