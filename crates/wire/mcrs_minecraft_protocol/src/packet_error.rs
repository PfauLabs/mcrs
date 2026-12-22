use thiserror::Error;

use crate::frame::FrameError;

#[derive(Debug, Error)]
pub enum PacketError {
    #[error(transparent)]
    Codec(#[from] mcrs_minecraft_wire::Error),
    #[error(transparent)]
    Frame(#[from] FrameError),
}
