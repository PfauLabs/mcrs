use std::io;

use mcrs_minecraft_network::PacketIoError;
use thiserror::Error;
use wtransport::error::ConnectionError;

#[derive(Debug, Error)]
pub(crate) enum SessionError {
    #[error(transparent)]
    PacketIo(#[from] PacketIoError),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    WebTransport(#[from] ConnectionError),
    #[error("the connection receiver is closed")]
    ReceiverClosed,
}

impl From<io::Error> for SessionError {
    fn from(error: io::Error) -> Self {
        Self::PacketIo(error.into())
    }
}
