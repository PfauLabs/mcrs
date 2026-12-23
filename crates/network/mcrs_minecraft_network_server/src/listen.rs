use crate::accept::{self, AcceptSettings};
use crate::intent::{DisconnectTexts, IntentSettings};
use crate::listen_error::ListenError;
use crate::status::{StatusFrames, StatusPlayers, StatusSettings};
use crate::{lan, webtransport};
use bytes::Bytes;
use mcrs_minecraft_network::{ConnectionPackets, KeepAliveSource, RawConnection};
use mcrs_minecraft_protocol::frame::{CompressedHeader, TransformSelector};
use socket2::{Domain, Protocol, Socket, Type};
use std::net::{IpAddr, SocketAddr};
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
    pub per_ip_accept_limit: bool,
    pub proxy_upstreams: Vec<IpAddr>,
    pub disconnect: DisconnectTexts,
    pub keep_alive: KeepAliveSource,
    pub compressed_header: Option<CompressedHeader>,
    pub selector: S,
}

pub struct Listening<S: TransformSelector> {
    pub address: SocketAddr,
    pub webtransport_address: SocketAddr,
    pub certificate_hash: [u8; 32],
    pub connections: Receiver<Box<RawConnection<S::Transform>>>,
    pub status: StatusFrames,
    pub accept: PendingAccept<S>,
}

pub struct PendingAccept<S: TransformSelector> {
    runtime: Handle,
    listener: TcpListener,
    endpoint: Endpoint<Server>,
    accept: AcceptSettings,
    intent: IntentSettings<S>,
    bound: SocketAddr,
    announce_on_lan: bool,
    motd: String,
    connections: Sender<Box<RawConnection<S::Transform>>>,
}

impl<S: TransformSelector> PendingAccept<S> {
    pub fn start(self) {
        let _guard = self.runtime.enter();
        tokio::spawn(webtransport::start_accept_loop(
            self.intent.clone(),
            self.endpoint,
        ));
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
    let intent = IntentSettings {
        enable_status: settings.enable_status,
        accepts_transfers: settings.accepts_transfers,
        status: status_recv,
        connections: connections_send.clone(),
        own: ConnectionPackets {
            disconnect: settings.disconnect.bodies()?,
            keep_alive: settings.keep_alive,
        },
        compressed_header: settings.compressed_header,
        selector: settings.selector,
    };
    let accept = AcceptSettings {
        per_ip_limit: settings.per_ip_accept_limit,
        proxy_upstreams: settings
            .proxy_upstreams
            .iter()
            .map(IpAddr::to_canonical)
            .collect(),
    };
    status.publish(&StatusPlayers::default())?;

    let (endpoint, webtransport_address, certificate_hash) = {
        let _guard = runtime.enter();
        webtransport::bind(settings.address)?
    };

    Ok(Listening {
        address: bound,
        webtransport_address,
        certificate_hash,
        connections,
        status,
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
        },
    })
}
