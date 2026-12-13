use crate::RawConnection;
use crate::connect::{self, AcceptSettings};
use crate::intent::{IntentSettings, StatusPlayers, StatusSettings, status_frame};
use crate::{lan, webtransport};
use base64::engine::general_purpose::STANDARD;
use bytes::Bytes;
use socket2::{Domain, Protocol, Socket, Type};
use std::net::{IpAddr, SocketAddr};
use tokio::net::TcpListener;
use tokio::runtime::Handle;
use tokio::sync::mpsc::{Receiver, Sender, channel};
use tokio::sync::watch;
use tracing::{info, warn};
use wtransport::Endpoint;
use wtransport::endpoint::endpoint_side::Server;

const SERVER_ICON: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../assets/mcrs/server-icon.png"
));

#[must_use]
pub fn default_favicon() -> String {
    use base64::Engine;
    format!("data:image/png;base64,{}", STANDARD.encode(SERVER_ICON))
}

pub struct ListenSettings {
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
}

pub struct Listening {
    pub address: SocketAddr,
    pub webtransport_address: SocketAddr,
    pub certificate_hash: [u8; 32],
    pub connections: Receiver<Box<RawConnection>>,
    pub status: StatusFrames,
    pub accept: PendingAccept,
}

pub struct StatusFrames {
    sender: watch::Sender<Bytes>,
    settings: StatusSettings,
}

impl StatusFrames {
    pub fn publish(&self, players: &StatusPlayers) -> anyhow::Result<()> {
        self.sender
            .send_replace(status_frame(players, &self.settings)?);
        Ok(())
    }
}

pub struct PendingAccept {
    runtime: Handle,
    listener: TcpListener,
    endpoint: Endpoint<Server>,
    accept: AcceptSettings,
    intent: IntentSettings,
    bound: SocketAddr,
    announce_on_lan: bool,
    motd: String,
    connections: Sender<Box<RawConnection>>,
}

impl PendingAccept {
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
        tokio::spawn(connect::start_accept_loop(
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
    socket.listen(connect::ACCEPT_BACKLOG)?;
    socket.set_nonblocking(true)?;
    Ok(socket.into())
}

pub fn listen(settings: ListenSettings, runtime: &Handle) -> anyhow::Result<Listening> {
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
