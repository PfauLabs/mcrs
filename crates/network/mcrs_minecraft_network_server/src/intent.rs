use crate::accept_outcome::AcceptOutcome;
use crate::forwarding::ForwardedIdentity;
use crate::forwarding::bungeecord::{BungeeCordTrust, ForwardedClient};
use crate::listen_error::EncodeError;
use crate::session_error::SessionError;
use bytes::Bytes;
use mcrs_minecraft_network::packet_io::{ByteStream, Inbound, PacketIo};
use mcrs_minecraft_network::{ConnectionPackets, DisconnectBodies, FrameHook, Peer, RawConnection};
use mcrs_minecraft_protocol::frame::{CloseClass, TransformSelector};
use mcrs_minecraft_protocol::handshake::Intent;
use mcrs_minecraft_protocol::handshake::ServerboundHandshake;
use mcrs_minecraft_protocol::login::ClientboundLoginDisconnect;
use mcrs_minecraft_protocol::status::PingRequest;
use mcrs_minecraft_protocol::status::PongResponse;
use mcrs_minecraft_protocol::{Bounded, ConnectionState, Decode, Packet, PacketSide, VarInt};
use mcrs_minecraft_protocol::{EndpointProfile, configuration, game};
use mcrs_minecraft_text::Text;
use std::net::SocketAddr;
use std::time::Duration;
use tokio::sync::mpsc::Sender;
use tokio::sync::watch;
use tokio::time::timeout;
use tracing::{debug, info};

#[derive(Clone)]
pub(crate) struct IntentSettings<S: TransformSelector> {
    pub(crate) enable_status: bool,
    pub(crate) accepts_transfers: bool,
    pub(crate) status: watch::Receiver<Bytes>,
    pub(crate) connections: Sender<AcceptedConnection<S::Transform>>,
    pub(crate) own: ConnectionPackets,
    pub(crate) selector: S,
    pub(crate) wake: Option<flume::Sender<()>>,
    pub(crate) bungeecord: Option<BungeeCordTrust>,
}

pub struct AcceptedConnection<T> {
    pub raw: Box<RawConnection<T>>,
    pub identity: Option<ForwardedIdentity>,
}

#[derive(Clone, Debug)]
pub struct DisconnectTexts {
    pub protocol: Text,
    pub internal: Text,
    pub timeout: Text,
}

impl Default for DisconnectTexts {
    fn default() -> Self {
        Self {
            protocol: Text::translate(
                "disconnect.genericReason",
                vec![Text::text("Malformed packet")],
            ),
            internal: Text::translate(
                "disconnect.genericReason",
                vec![Text::text("Internal server error")],
            ),
            timeout: Text::translate("disconnect.timeout", []),
        }
    }
}

impl DisconnectTexts {
    pub(crate) fn bodies(&self) -> Result<DisconnectBodies, EncodeError> {
        let mut bodies = DisconnectBodies::default();
        for (class, text) in [
            (CloseClass::Protocol, &self.protocol),
            (CloseClass::Internal, &self.internal),
            (CloseClass::Timeout, &self.timeout),
        ] {
            let json = serde_json::to_string(text)?;
            bodies = bodies
                .with(
                    class,
                    &ClientboundLoginDisconnect {
                        reason: Bounded(&json),
                    },
                )?
                .with(
                    class,
                    &configuration::ClientboundDisconnect {
                        reason: text.clone(),
                    },
                )?
                .with(
                    class,
                    &game::ClientboundDisconnect {
                        reason: text.clone(),
                    },
                )?;
        }
        Ok(bodies)
    }
}

const OUTDATED_BELOW: i32 = 754;

fn unsupported_version_reason(selector: &impl TransformSelector, protocol_version: i32) -> Text {
    let oldest = selector.oldest();
    let native = EndpointProfile::NATIVE;
    let key = if protocol_version < OUTDATED_BELOW {
        "multiplayer.disconnect.outdated_client"
    } else {
        "multiplayer.disconnect.incompatible"
    };
    let range = if oldest.first_release() == native.last_release() {
        native.last_release().to_owned()
    } else {
        format!("{} to {}", oldest.first_release(), native.last_release())
    };
    Text::translate(key, vec![Text::text(range)])
}

const REFUSAL_CLOSE_TIMEOUT: Duration = Duration::from_secs(1);

async fn refuse_login<S: ByteStream>(
    mut io: PacketIo<S>,
    reason: &Text,
) -> Result<(), SessionError> {
    let reason = serde_json::to_string(reason)?;
    io.send_packet(&ClientboundLoginDisconnect {
        reason: Bounded(&reason),
    })
    .await?;
    close_gracefully(io).await;
    Ok(())
}

async fn close_gracefully<S: ByteStream>(io: PacketIo<S>) {
    match timeout(REFUSAL_CLOSE_TIMEOUT, io.close()).await {
        Ok(Ok(())) => {}
        Ok(Err(error)) => debug!(%error, "closing the refused connection failed"),
        Err(elapsed) => debug!(%elapsed, "closing the refused connection timed out"),
    }
}

const BUNGEECORD_HOST_LIMIT: usize = 4096;

#[derive(Debug)]
struct BungeeCordHandshake<'a> {
    protocol_version: VarInt,
    host: Bounded<&'a str, BUNGEECORD_HOST_LIMIT>,
    intent: Intent,
}

impl<'a> Decode<'a> for BungeeCordHandshake<'a> {
    fn decode(r: &mut &'a [u8]) -> mcrs_minecraft_protocol::Result<Self> {
        let protocol_version = VarInt::decode(r)?;
        let host = Bounded::decode(r)?;
        let _port = u16::decode(r)?;
        Ok(Self {
            protocol_version,
            host,
            intent: Intent::decode(r)?,
        })
    }
}

impl Packet for BungeeCordHandshake<'_> {
    const ID: i32 = ServerboundHandshake::ID;
    const NAME: &'static str = ServerboundHandshake::NAME;
    const SIDE: PacketSide = ServerboundHandshake::SIDE;
    const STATE: ConnectionState = ServerboundHandshake::STATE;
}

pub(crate) async fn handle_intent<S: ByteStream, X: TransformSelector>(
    settings: IntentSettings<X>,
    mut io: PacketIo<S>,
    peer: Peer,
    frame_hook: Option<FrameHook>,
) -> Result<AcceptOutcome, SessionError> {
    debug!("Handling intent from {}", peer.nearest_addr());
    let (VarInt(protocol_version), host, intent) = if settings.bungeecord.is_some() {
        let handshake = io.recv_packet::<BungeeCordHandshake>().await?;
        (
            handshake.protocol_version,
            handshake.host.0,
            handshake.intent,
        )
    } else {
        let handshake = io.recv_packet::<ServerboundHandshake>().await?;
        (
            handshake.protocol_version,
            handshake.server_address.0,
            handshake.intent,
        )
    };

    match intent {
        Intent::Status => {
            if !settings.enable_status {
                close_gracefully(io).await;
                return Ok(AcceptOutcome::Refused);
            }
            let _request = io
                .recv_packet::<mcrs_minecraft_protocol::status::StatusRequest>()
                .await?;

            let frame = settings.status.borrow().clone();

            io.send_encoded(&frame).await?;

            if let Ok(ping) = io.recv_packet::<PingRequest>().await {
                io.send_packet(&PongResponse {
                    payload: ping.payload,
                })
                .await?;
            }
            Ok(AcceptOutcome::Status)
        }
        Intent::Transfer if !settings.accepts_transfers => {
            let reason = Text::translate("multiplayer.disconnect.transfers_disabled", vec![]);
            refuse_login(io, &reason).await?;
            Ok(AcceptOutcome::Refused)
        }
        Intent::Login | Intent::Transfer => {
            let Some((profile, transform)) = EndpointProfile::of(protocol_version)
                .and_then(|profile| Some((profile, settings.selector.select(profile)?)))
            else {
                let reason = unsupported_version_reason(&settings.selector, protocol_version);
                refuse_login(io, &reason).await?;
                return Ok(AcceptOutcome::Refused);
            };
            let (peer, identity) = match settings.bungeecord.as_ref().map(|trust| trust.check(host))
            {
                Some(Ok(ForwardedClient { address, identity })) => (
                    Peer::Known(SocketAddr::new(address, peer.nearest_addr().port())),
                    Some(identity),
                ),
                Some(Err(refusal)) => {
                    info!(peer = %peer.nearest_addr(), ?refusal, "login refused: forwarded handshake");
                    refuse_login(io, &refusal.reason()).await?;
                    return Ok(AcceptOutcome::Refused);
                }
                None => (peer, None),
            };
            let raw = io
                .with_pre_game_wake(settings.wake.clone())
                .into_raw_connection(
                    peer,
                    profile,
                    Inbound::FromClient,
                    transform,
                    Some(settings.own),
                    frame_hook,
                );
            settings
                .connections
                .send(AcceptedConnection {
                    raw: Box::new(raw),
                    identity,
                })
                .await
                .map_err(|_| SessionError::ReceiverClosed)?;
            if let Some(wake) = settings.wake {
                let _ = wake.try_send(());
            }
            Ok(AcceptOutcome::Login)
        }
    }
}
