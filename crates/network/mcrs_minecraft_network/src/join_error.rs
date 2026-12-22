use std::io;

use mcrs_minecraft_login_rsa::RsaLoginError;
use mcrs_minecraft_login_x25519::{AgreementError, KeyDecodeError};
use mcrs_minecraft_protocol::PacketError;
use mcrs_minecraft_text::Text;
use thiserror::Error;

use crate::packet_io_error::PacketIoError;
use crate::session_end::SendError;

#[derive(Debug, Error)]
#[non_exhaustive]
pub enum JoinError {
    #[error("the login was refused: {0}")]
    Refused(Text),
    #[error("no login switch mode is known for protocol version {0}")]
    UnknownProtocol(i32),
    #[error("unexpected login packet {0:#04x}")]
    UnexpectedPacket(i32),
    #[error("a second key exchange")]
    SecondKeyExchange,
    #[error("the challenge has {0} bytes, not 4")]
    ChallengeLength(usize),
    #[error(transparent)]
    Rsa(#[from] RsaLoginError),
    #[error(transparent)]
    ServerKey(#[from] KeyDecodeError),
    #[error(transparent)]
    Agreement(#[from] AgreementError),
    #[error(transparent)]
    PacketIo(#[from] PacketIoError),
    #[error(transparent)]
    Send(#[from] SendError),
}

impl From<io::Error> for JoinError {
    fn from(error: io::Error) -> Self {
        Self::PacketIo(error.into())
    }
}

impl From<PacketError> for JoinError {
    fn from(error: PacketError) -> Self {
        Self::PacketIo(error.into())
    }
}

impl From<mcrs_minecraft_protocol::Error> for JoinError {
    fn from(error: mcrs_minecraft_protocol::Error) -> Self {
        Self::PacketIo(error.into())
    }
}
