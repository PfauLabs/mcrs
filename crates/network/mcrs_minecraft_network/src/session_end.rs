use std::{fmt, io};

use bytes::{Bytes, BytesMut};
use mcrs_minecraft_protocol::frame::{Budget, CloseClass, FrameError, TransformFault};
use mcrs_minecraft_protocol::{
    ConnectionState, Encode, Packet, PacketError, RECORD_LENGTH_BYTES, write_record,
};

#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EndReason {
    PeerClosed,
    Io(io::ErrorKind),
    Frame(FrameError),
    Budget(Budget),
    Transform(TransformFault),
    Timeout,
    UnexpectedKeepAlive,
    Stalled,
    Internal,
}

impl EndReason {
    #[must_use]
    pub fn socket_lost(self) -> bool {
        matches!(
            self,
            Self::PeerClosed | Self::Io(_) | Self::Stalled | Self::Internal
        )
    }
}

impl fmt::Display for EndReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PeerClosed => f.write_str("the peer closed the connection"),
            Self::Io(kind) => write!(f, "the socket failed: {kind}"),
            Self::Frame(error) => write!(f, "a malformed frame: {error}"),
            Self::Budget(budget) => write!(f, "over a budget: {budget}"),
            Self::Transform(fault) => write!(f, "{fault}"),
            Self::Timeout => f.write_str("the peer did not answer in time"),
            Self::UnexpectedKeepAlive => {
                f.write_str("the peer answered a keep-alive that the connection did not send")
            }
            Self::Stalled => f.write_str("the socket took no bytes in time"),
            Self::Internal => f.write_str("a connection task ended with no reason"),
        }
    }
}

#[derive(Debug)]
pub enum SendError {
    Ended(EndReason),
    Encode(PacketError),
}

impl fmt::Display for SendError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Ended(reason) => write!(f, "the session has ended: {reason}"),
            Self::Encode(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for SendError {}

impl From<mcrs_minecraft_protocol::Error> for SendError {
    fn from(error: mcrs_minecraft_protocol::Error) -> Self {
        Self::Encode(error.into())
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WriterReport {
    pub unchanged: u64,
    pub translated: u64,
    pub held: usize,
    pub last_out: Option<i32>,
    pub end: Option<EndReason>,
}

#[derive(Clone, Debug, Default)]
pub struct ConnectionPackets {
    pub disconnect: DisconnectBodies,
    pub keep_alive: KeepAliveSource,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum KeepAliveSource {
    Connection,
    #[default]
    Application,
}

#[derive(Clone, Debug, Default)]
pub struct DisconnectBodies {
    bodies: Vec<(ConnectionState, CloseClass, Bytes)>,
}

impl DisconnectBodies {
    pub fn with<P: Packet + Encode>(
        mut self,
        class: CloseClass,
        packet: &P,
    ) -> mcrs_minecraft_protocol::Result<Self> {
        let mut record = BytesMut::new();
        write_record(&mut record, packet)?;
        let body = record.split_off(RECORD_LENGTH_BYTES).freeze();
        self.bodies.push((P::STATE, class, body));
        Ok(self)
    }

    pub(crate) fn body(&self, state: ConnectionState, class: CloseClass) -> Option<&[u8]> {
        self.bodies
            .iter()
            .find(|(row_state, row_class, _)| *row_state == state && *row_class == class)
            .map(|(_, _, body)| &body[..])
    }
}
