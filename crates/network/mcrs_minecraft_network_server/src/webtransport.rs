use crate::accept::{AcceptGate, HANDLE_CONNECTION_TIMEOUT};
use crate::accept_outcome::{AcceptOutcome, AcceptOutcomes, count};
use crate::intent::{IntentSettings, handle_intent};
use crate::listen_error::ListenError;
use crate::session_error::SessionError;
use mcrs_minecraft_network::Peer;
use mcrs_minecraft_network::certificate_hash_to_hex;
use mcrs_minecraft_network::packet_io::{ByteStream, PacketIo};
use mcrs_minecraft_protocol::frame::TransformSelector;
use std::net::SocketAddr;
use std::pin::Pin;
use std::task::{Context, Poll};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::sync::watch;
use tokio::time::timeout;
use tracing::{info, warn};
use wtransport::endpoint::IncomingSession;
use wtransport::endpoint::endpoint_side::Server;
use wtransport::stream::BiStream;
use wtransport::{Connection, Endpoint, Identity, RecvStream, SendStream, ServerConfig};

#[derive(Clone, Copy, Debug)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::resource::Resource))]
pub struct WebTransportEndpoint {
    pub address: SocketAddr,
    pub certificate_hash: [u8; 32],
}

impl WebTransportEndpoint {
    #[must_use]
    pub fn certificate_hash_hex(&self) -> String {
        certificate_hash_to_hex(&self.certificate_hash)
    }
}

pub(crate) struct SessionStream<S> {
    stream: S,
    session: Connection,
}

impl<S: AsyncRead + Unpin> AsyncRead for SessionStream<S> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.stream).poll_read(cx, buf)
    }
}

impl<S: AsyncWrite + Unpin> AsyncWrite for SessionStream<S> {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        Pin::new(&mut self.stream).poll_write(cx, buf)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.stream).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.stream).poll_shutdown(cx)
    }
}

impl ByteStream for SessionStream<BiStream> {
    type Reader = SessionStream<RecvStream>;
    type Writer = SendStream;

    fn split_stream(self) -> (Self::Reader, Self::Writer) {
        let (send, recv) = self.stream.split();
        (
            SessionStream {
                stream: recv,
                session: self.session,
            },
            send,
        )
    }
}

pub(crate) fn bind(
    address: SocketAddr,
) -> Result<(Endpoint<Server>, WebTransportEndpoint), ListenError> {
    let identity = Identity::self_signed(["localhost", "127.0.0.1", "::1"])?;
    let certificate_hash = *identity
        .certificate_chain()
        .as_slice()
        .first()
        .ok_or(ListenError::NoCertificate)?
        .hash()
        .as_ref();
    let config = ServerConfig::builder()
        .with_bind_address(address)
        .with_identity(identity)
        .build();
    let endpoint = Endpoint::server(config)?;
    let published = WebTransportEndpoint {
        address: endpoint.local_addr()?,
        certificate_hash,
    };
    info!(
        "WebTransport listening on {} (certificate hash {})",
        published.address,
        published.certificate_hash_hex()
    );
    Ok((endpoint, published))
}

pub(crate) async fn start_accept_loop<X: TransformSelector>(
    intent: IntentSettings<X>,
    endpoint: Endpoint<Server>,
    outcomes: watch::Sender<AcceptOutcomes>,
) {
    let mut gate = AcceptGate::new();

    loop {
        let Some(slot) = gate.handshake_slot().await else {
            return;
        };
        let incoming = endpoint.accept().await;
        let remote_addr = incoming.remote_address();
        if !gate.admit(remote_addr.ip()) {
            count(&outcomes, AcceptOutcome::RateLimited);
            incoming.refuse();
            continue;
        }
        let intent = intent.clone();
        let outcomes = outcomes.clone();
        tokio::spawn(async move {
            let _slot = slot;
            let handled = timeout(
                HANDLE_CONNECTION_TIMEOUT,
                handle_session(intent, incoming, remote_addr),
            )
            .await;
            let outcome = match handled {
                Ok(Ok(outcome)) => outcome,
                Ok(Err(e)) => {
                    warn!("{} WebTransport session failed: {}", remote_addr, e);
                    AcceptOutcome::Failed
                }
                Err(e) => {
                    warn!("{} WebTransport handshake timed out: {}", remote_addr, e);
                    AcceptOutcome::TimedOut
                }
            };
            count(&outcomes, outcome);
        });
    }
}

async fn handle_session<X: TransformSelector>(
    intent: IntentSettings<X>,
    incoming: IncomingSession,
    remote_addr: SocketAddr,
) -> Result<AcceptOutcome, SessionError> {
    let session = incoming.await?.accept().await?;
    let stream = BiStream::join(session.accept_bi().await?);
    let io = PacketIo::new(SessionStream { stream, session });
    handle_intent(intent, io, Peer::Known(remote_addr), None).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcrs_minecraft_network::certificate_hash_from_hex;

    #[test]
    fn a_published_certificate_hash_round_trips_through_its_hex() {
        let endpoint = WebTransportEndpoint {
            address: "127.0.0.1:25565".parse().unwrap(),
            certificate_hash: std::array::from_fn(|i| (i * 7 + 3) as u8),
        };
        let parsed = certificate_hash_from_hex(&endpoint.certificate_hash_hex()).unwrap();
        assert_eq!(parsed, endpoint.certificate_hash);
    }
}
