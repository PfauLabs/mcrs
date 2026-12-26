use std::io;

use mcrs_minecraft_network_readers::ReaderStartError;
use mcrs_minecraft_protocol::PacketError;
use thiserror::Error;
use wtransport::tls::error::InvalidSan;

#[derive(Debug, Error)]
pub enum EncodeError {
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Packet(#[from] PacketError),
}

impl From<mcrs_minecraft_protocol::Error> for EncodeError {
    fn from(error: mcrs_minecraft_protocol::Error) -> Self {
        Self::Packet(error.into())
    }
}

#[derive(Debug, Error)]
#[non_exhaustive]
pub enum ListenError {
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error(transparent)]
    Encode(#[from] EncodeError),
    #[error(transparent)]
    Identity(#[from] InvalidSan),
    #[error(transparent)]
    Reader(#[from] ReaderStartError),
    #[error("the self-signed identity holds no certificate")]
    NoCertificate,
}
