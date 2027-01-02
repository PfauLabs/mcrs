use std::io;

use mcrs_minecraft_login_rsa::RsaLoginError;
use mcrs_minecraft_login_x25519::{AgreementError, KeyDecodeError};
use mcrs_minecraft_protocol::{BodyError, PacketError};
use mcrs_minecraft_text::Text;
use thiserror::Error;

use crate::packet_io_error::PacketIoError;
use crate::session_end::SendError;

#[derive(Debug, Error)]
#[non_exhaustive]
pub enum JoinError {
    #[error("the login was refused: {0}")]
    Refused(Text),
    #[error("the server ended the configuration: {0}")]
    Kicked(Text),
    #[error("the server asks for the acceptance of its code of conduct")]
    CodeOfConduct,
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
    #[error("the configuration failed: {0}")]
    Configuration(#[source] PacketIoError),
    #[error(transparent)]
    PacketIo(#[from] PacketIoError),
}

impl From<io::Error> for JoinError {
    fn from(error: io::Error) -> Self {
        Self::PacketIo(error.into())
    }
}

impl From<SendError> for JoinError {
    fn from(error: SendError) -> Self {
        Self::PacketIo(error.into())
    }
}

impl From<PacketError> for JoinError {
    fn from(error: PacketError) -> Self {
        Self::PacketIo(error.into())
    }
}

impl From<BodyError> for JoinError {
    fn from(error: BodyError) -> Self {
        Self::PacketIo(error.into())
    }
}
