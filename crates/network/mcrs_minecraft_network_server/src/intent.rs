use bytes::Bytes;
use mcrs_minecraft_core::VERSION;
use mcrs_minecraft_network::RawConnection;
use mcrs_minecraft_network::packet_io::{ByteStream, Inbound, PacketIo};
use mcrs_minecraft_protocol::Bounded;
use mcrs_minecraft_protocol::LoginVersion;
use mcrs_minecraft_protocol::handshake::Intent;
use mcrs_minecraft_protocol::handshake::ServerboundHandshake;
use mcrs_minecraft_protocol::login::ClientboundLoginDisconnect;
use mcrs_minecraft_protocol::status::PingRequest;
use mcrs_minecraft_protocol::status::PongResponse;
use mcrs_minecraft_text::Text;
use std::time::Duration;
use tokio::sync::mpsc::Sender;
use tokio::sync::watch;
use tokio::time::timeout;
use tracing::debug;

#[derive(Clone)]
pub(crate) struct IntentSettings {
    pub(crate) enable_status: bool,
    pub(crate) accepts_transfers: bool,
    pub(crate) status: watch::Receiver<Bytes>,
    pub(crate) connections: Sender<Box<RawConnection>>,
}

fn unsupported_version_reason(protocol_version: i32) -> Text {
    let key = if protocol_version < 754 {
        "multiplayer.disconnect.outdated_client"
    } else {
        "multiplayer.disconnect.incompatible"
    };
    Text::translate(key, vec![Text::from(VERSION.name)])
}

const REFUSAL_CLOSE_TIMEOUT: Duration = Duration::from_secs(1);

async fn refuse_login<S: ByteStream>(mut io: PacketIo<S>, reason: &Text) -> anyhow::Result<()> {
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

pub(crate) async fn handle_intent<S: ByteStream>(
    settings: IntentSettings,
    mut io: PacketIo<S>,
    remote_addr: std::net::SocketAddr,
) -> anyhow::Result<()> {
    debug!("Handling intent from {}", remote_addr);
    let handshake = io.recv_packet::<ServerboundHandshake>().await?;
    let intent = handshake.intent;
    let protocol_version = handshake.protocol_version.0;

    match intent {
        Intent::Status => {
            if !settings.enable_status {
                close_gracefully(io).await;
                return Ok(());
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
        }
        Intent::Transfer if !settings.accepts_transfers => {
            let reason = Text::translate("multiplayer.disconnect.transfers_disabled", vec![]);
            refuse_login(io, &reason).await?;
        }
        Intent::Login | Intent::Transfer => {
            let Some(login_version) = LoginVersion::of(protocol_version) else {
                return refuse_login(io, &unsupported_version_reason(protocol_version)).await;
            };
            let raw_connection =
                io.into_raw_connection(remote_addr, login_version, Inbound::FromClient);
            settings.connections.send(Box::new(raw_connection)).await?;
        }
    }
    Ok(())
}
