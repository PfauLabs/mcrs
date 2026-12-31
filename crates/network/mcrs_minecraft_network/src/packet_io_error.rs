use std::io;

use mcrs_minecraft_protocol::frame::FrameError;
use mcrs_minecraft_protocol::{BodyError, PacketError};
use thiserror::Error;

use crate::session_end::SendError;

#[derive(Debug, Error)]
#[non_exhaustive]
pub enum PacketIoError {
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error(transparent)]
    Packet(#[from] PacketError),
    #[error(transparent)]
    Send(#[from] SendError),
    #[error("expected {expected} (id {expected_id}), received id {received}")]
    UnexpectedPacket {
        expected: &'static str,
        expected_id: i32,
        received: i32,
    },
    #[error("the server asked for encryption that is already on")]
    CipherAlreadyOn,
    #[error("the server asked for encryption before a key exchange")]
    CipherWithoutKeys,
}

impl From<BodyError> for PacketIoError {
    fn from(error: BodyError) -> Self {
        Self::Packet(error.into())
    }
}

impl From<FrameError> for PacketIoError {
    fn from(error: FrameError) -> Self {
        Self::Packet(error.into())
    }
}
