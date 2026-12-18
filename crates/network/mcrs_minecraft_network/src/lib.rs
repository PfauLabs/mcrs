#[cfg(target_family = "wasm")]
pub mod browser;
pub mod identity;
mod inbound;
pub mod join;
mod outbound;
pub mod packet_io;
mod session_end;
mod shared_frames;
mod writer_signal;
#[cfg(not(target_family = "wasm"))]
mod writer_wakes;

#[cfg(not(target_family = "wasm"))]
pub use std::time::Instant;
#[cfg(target_family = "wasm")]
pub use web_time::Instant;

pub use crate::outbound::MAX_QUEUED_BYTES_PER_SOCKET;
#[cfg(not(target_family = "wasm"))]
pub use crate::outbound::OutboundReceiver;
pub use crate::packet_io::{Inbound, RawConnection};
pub use crate::session_end::{DisconnectBodies, EndReason, SendError, WriterReport};
pub use crate::shared_frames::{SharedAppend, SharedFrames};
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

pub fn certificate_hash_from_hex(hex: &str) -> anyhow::Result<[u8; 32]> {
    let hex = hex.trim();
    if hex.len() != 64 {
        anyhow::bail!(
            "a SHA-256 certificate hash is 64 hex digits, got {}",
            hex.len()
        );
    }
    let mut hash = [0u8; 32];
    for (byte, &[high, low]) in hash.iter_mut().zip(hex.as_bytes().as_chunks::<2>().0) {
        let (Some(high), Some(low)) = (Hex::digit(high), Hex::digit(low)) else {
            anyhow::bail!("a SHA-256 certificate hash holds hex digits only");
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
