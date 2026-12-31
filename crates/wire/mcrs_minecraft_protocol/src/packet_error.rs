use thiserror::Error;

use crate::Packet;
use crate::frame::FrameError;

#[derive(Debug, Error)]
#[error("{packet}: {error}")]
pub struct BodyError {
    pub packet: &'static str,
    pub error: mcrs_minecraft_wire::Error,
}

impl BodyError {
    pub fn of<P: Packet>(error: mcrs_minecraft_wire::Error) -> Self {
        Self {
            packet: P::NAME,
            error,
        }
    }
}

#[derive(Debug, Error)]
#[error("length {len} exceeds the maximum {max}", max = u32::MAX)]
pub struct RecordTooLong {
    pub len: usize,
}

#[derive(Debug, Error)]
pub enum PacketError {
    #[error(transparent)]
    Body(#[from] BodyError),
    #[error(transparent)]
    Record(#[from] RecordTooLong),
    #[error(transparent)]
    Frame(#[from] FrameError),
}
