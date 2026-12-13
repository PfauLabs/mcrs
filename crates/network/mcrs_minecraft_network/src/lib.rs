#[cfg(target_family = "wasm")]
pub mod browser;
#[cfg(feature = "bevy")]
pub mod client;
#[cfg(all(feature = "bevy", not(target_family = "wasm")))]
pub mod connect;
#[cfg(feature = "bevy")]
pub mod event;
mod forwarding_secret;
pub mod identity;
mod inbound;
#[cfg(all(feature = "bevy", not(target_family = "wasm")))]
mod intent;
pub mod join;
#[cfg(all(feature = "bevy", not(target_family = "wasm")))]
pub mod lan;
#[cfg(all(feature = "bevy", not(target_family = "wasm")))]
mod listen;
#[cfg(feature = "bevy")]
pub mod metrics;
mod outbound;
pub mod packet_io;
mod ping_limits;
mod play_pings;
#[cfg(all(feature = "bevy", not(target_family = "wasm")))]
mod proxy_header;
mod shared_frames;
#[cfg(all(feature = "bevy", not(target_family = "wasm")))]
pub mod webtransport;
mod writer_signal;
#[cfg(not(target_family = "wasm"))]
mod writer_wakes;

#[cfg(not(target_family = "wasm"))]
pub use std::time::Instant;
#[cfg(target_family = "wasm")]
pub use web_time::Instant;

pub use crate::forwarding_secret::{
    EmptyForwardingSecret, FORWARDING_CHANNEL, ForwardedPlayer, ForwardingRefusal,
    ForwardingSecret, forwarding_query,
};
pub use crate::outbound::MAX_QUEUED_BYTES_PER_SOCKET;
#[cfg(not(target_family = "wasm"))]
pub use crate::outbound::OutboundReceiver;
pub use crate::packet_io::{Inbound, RawConnection};
pub use crate::ping_limits::PingLimits;
pub use crate::play_pings::PlayPings;
pub use crate::shared_frames::{SharedAppend, SharedFrames};
#[cfg(not(target_family = "wasm"))]
pub use crate::writer_wakes::WriterWakes;
pub use mcrs_minecraft_protocol::ConnectionState;

use bytes::Bytes;
use mcrs_minecraft_move_validate::Verdict;

#[cfg(all(feature = "bevy", not(target_family = "wasm")))]
pub use intent::StatusPlayers;
#[cfg(all(feature = "bevy", not(target_family = "wasm")))]
pub use listen::{ListenSettings, Listening, PendingAccept, StatusFrames, default_favicon, listen};

#[derive(Clone, Debug)]
pub struct ReceivedPacket {
    pub timestamp: Instant,
    pub id: i32,
    pub payload: Bytes,
    pub verdict: Option<Verdict>,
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
    for (byte, pair) in hash.iter_mut().zip(hex.as_bytes().as_chunks::<2>().0) {
        *byte = u8::from_str_radix(std::str::from_utf8(pair)?, 16)?;
    }
    Ok(hash)
}

#[cfg(test)]
#[cfg(all(feature = "bevy", not(target_family = "wasm")))]
mod tests {
    use super::*;

    #[test]
    fn a_truncated_certificate_hash_is_refused() {
        assert!(certificate_hash_from_hex("abcd").is_err());
        assert!(certificate_hash_from_hex(&"z".repeat(64)).is_err());
    }
}
