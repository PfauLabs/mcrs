#[cfg(target_family = "wasm")]
pub mod browser;
mod certificate_hash_error;
mod frame_jobs;
mod frame_output;
pub mod identity;
mod inbound;
pub mod join;
mod join_error;
mod keep_alive;
mod outbound;
pub mod packet_io;
mod packet_io_error;
mod session_end;
mod shared_frames;
mod traffic;
#[cfg(not(target_family = "wasm"))]
mod writer_wakes;

#[cfg(not(target_family = "wasm"))]
pub use std::time::Instant;
#[cfg(target_family = "wasm")]
pub use web_time::Instant;

pub use crate::certificate_hash_error::CertificateHashError;
pub use crate::frame_jobs::{FrameJobs, FrameTask, MadeFrames, PlannedForms, TransformRequest};
pub use crate::frame_output::{CompressedFrame, FrameBody, FrameHook};
pub use crate::inbound::{InboundSender, Refused};
pub use crate::join_error::JoinError;
pub use crate::outbound::MAX_QUEUED_BYTES_PER_SOCKET;
#[cfg(not(target_family = "wasm"))]
pub use crate::outbound::OutboundReceiver;
pub use crate::outbound::{FrameBuffers, Framing, FramingJob, StartFraming, TransformLoan};
pub use crate::packet_io::{ConnectionWriter, Inbound, Peer, RawConnection};
pub use crate::packet_io_error::PacketIoError;
pub use crate::session_end::{
    ConnectionPackets, DisconnectBodies, EndReason, KeepAliveSource, SendError,
};
pub use crate::shared_frames::{
    FrameUse, PacketKey, Recipients, SharedAppend, SharedBlocks, SharedFrames, SharedFramesSize,
};
pub use crate::traffic::{PoolTime, PoolWork, PoolWorkKind, Traffic, TrafficMeter};
#[cfg(not(target_family = "wasm"))]
pub use crate::writer_wakes::WriterWakes;

use bytes::Bytes;
use mcrs_minecraft_move_validate::Verdict;
use mcrs_minecraft_wire::Hex;

#[derive(Clone, Debug)]
pub struct ReceivedPacket {
    pub timestamp: Instant,
    pub id: i32,
    pub payload: Bytes,
    pub verdict: Option<Verdict>,
    pub sources: u32,
}

pub fn certificate_hash_from_hex(hex: &str) -> Result<[u8; 32], CertificateHashError> {
    let hex = hex.trim();
    if hex.len() != 64 {
        return Err(CertificateHashError::Length(hex.len()));
    }
    let mut hash = [0u8; 32];
    for (byte, &[high, low]) in hash.iter_mut().zip(hex.as_bytes().as_chunks::<2>().0) {
        let (Some(high), Some(low)) = (Hex::digit(high), Hex::digit(low)) else {
            return Err(CertificateHashError::Digit);
        };
        *byte = high << 4 | low;
    }
    Ok(hash)
}

pub fn certificate_hash_to_hex(hash: &[u8; 32]) -> String {
    hash.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_truncated_certificate_hash_is_refused() {
        assert!(certificate_hash_from_hex("abcd").is_err());
        assert!(certificate_hash_from_hex(&"z".repeat(64)).is_err());
        assert!(certificate_hash_from_hex(&"+f".repeat(32)).is_err());
        assert_eq!(
            certificate_hash_from_hex(&"aB".repeat(32)).unwrap(),
            [0xab; 32]
        );
    }
}
