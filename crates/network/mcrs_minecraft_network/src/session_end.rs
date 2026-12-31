use std::{fmt, io};

use bytes::{Bytes, BytesMut};
use mcrs_minecraft_protocol::frame::{Budget, CloseClass, FrameError, TransformFault};
use mcrs_minecraft_protocol::{
    BodyError, ConnectionState, Encode, Packet, PacketError, record_packets, write_raw_record,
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
    pub(crate) fn socket_lost(self) -> bool {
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

impl std::error::Error for EndReason {}

#[derive(Debug)]
pub enum SendError {
    Ended(EndReason),
    Encode(PacketError),
}

impl From<BodyError> for SendError {
    fn from(error: BodyError) -> Self {
        Self::Encode(error.into())
    }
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
    rows: Bytes,
}

impl DisconnectBodies {
    pub fn with<P: Packet + Encode>(
        mut self,
        class: CloseClass,
        packet: &P,
    ) -> Result<Self, PacketError> {
        let mut row = row_key(P::STATE, class).to_vec();
        packet
            .encode_with_id(&mut row)
            .map_err(BodyError::of::<P>)?;
        let mut rows = BytesMut::from(self.rows);
        write_raw_record(&mut rows, &row)?;
        self.rows = rows.freeze();
        Ok(self)
    }

    pub(crate) fn body(&self, state: ConnectionState, class: CloseClass) -> Option<&[u8]> {
        let key = row_key(state, class);
        record_packets(&self.rows)
            .flatten()
            .find_map(|row| row.strip_prefix(&key))
    }
}

fn row_key(state: ConnectionState, class: CloseClass) -> [u8; 2] {
    [state as u8, class as u8]
}
