use bytes::{BufMut, BytesMut};
use tracing::warn;

use std::fmt::Display;
use std::mem;

use crate::frame::{Deflate, FrameError, encode_frame};
use crate::{CompressionThreshold, Encode, ErrorKind, Packet, PacketError, Result};

const KEPT_CAPACITY: usize = 64 * 1024;

#[derive(Default)]
pub struct PacketEncoder {
    buf: BytesMut,
    deflate: Option<Deflate>,
}

impl PacketEncoder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn append_packet<P>(
        &mut self,
        pkt: &P,
        threshold: CompressionThreshold,
    ) -> Result<(), PacketError>
    where
        P: Packet + Encode,
    {
        let start = self.buf.len();

        if let Err(error) = pkt.encode_with_id((&mut self.buf).writer()) {
            self.buf.truncate(start);
            return Err(error.into());
        }

        encode_frame(&mut self.buf, start, threshold, &mut self.deflate)?;
        Ok(())
    }

    pub fn append_encoded(
        &mut self,
        packet: &[u8],
        threshold: CompressionThreshold,
    ) -> Result<(), FrameError> {
        let start = self.buf.len();
        self.buf.extend_from_slice(packet);
        encode_frame(&mut self.buf, start, threshold, &mut self.deflate)
    }

    pub fn take(&mut self) -> BytesMut {
        if self.buf.capacity() > KEPT_CAPACITY {
            mem::take(&mut self.buf)
        } else {
            self.buf.split()
        }
    }
}

pub trait WritePacket {
    type Error: Display;

    fn write_packet<P>(&mut self, packet: &P)
    where
        P: Packet + Encode,
    {
        if let Err(e) = self.write_packet_fallible(packet) {
            warn!(
                "failed to write {:?} {:?} packet '{}': {e}",
                P::STATE,
                P::SIDE,
                P::NAME
            );
        }
    }

    fn write_packet_fallible<P>(&mut self, packet: &P) -> Result<(), Self::Error>
    where
        P: Packet + Encode;
}

pub const RECORD_LENGTH_BYTES: usize = size_of::<u32>();

pub fn write_record<P: Packet + Encode>(records: &mut BytesMut, packet: &P) -> Result<()> {
    let start = records.len();
    records.put_u32(0);
    if let Err(error) = packet.encode_with_id(records.writer()) {
        records.truncate(start);
        return Err(error);
    }
    let body = records.len() - start - RECORD_LENGTH_BYTES;
    let Ok(length) = u32::try_from(body) else {
        records.truncate(start);
        return Err(ErrorKind::TooLong {
            len: body,
            max: u32::MAX as usize,
        }
        .into());
    };
    if let Some(prefix) = records.get_mut(start..start + RECORD_LENGTH_BYTES) {
        prefix.copy_from_slice(&length.to_be_bytes());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use bytes::Bytes;

    use super::*;
    use crate::frame::{FrameError, MAX_FRAME_BODY, MAX_UNCOMPRESSED_PACKET};
    use crate::{ConnectionState, PacketDecoder, PacketSide};

    #[derive(Debug)]
    struct Raw(Vec<u8>);

    impl Packet for Raw {
        const ID: i32 = 0x2A;
        const NAME: &'static str = "Raw";
        const SIDE: PacketSide = PacketSide::Clientbound;
        const STATE: ConnectionState = ConnectionState::Game;
    }

    impl Encode for Raw {
        fn encode(&self, mut w: impl Write) -> crate::Result<()> {
            w.write_all(&self.0)?;
            Ok(())
        }
    }

    #[derive(Debug)]
    struct Failing;

    impl Packet for Failing {
        const ID: i32 = 0x2B;
        const NAME: &'static str = "Failing";
        const SIDE: PacketSide = PacketSide::Clientbound;
        const STATE: ConnectionState = ConnectionState::Game;
    }

    impl Encode for Failing {
        fn encode(&self, mut w: impl Write) -> crate::Result<()> {
            w.write_all(&[1, 2, 3])?;
            crate::wire::bail!("refused after writing")
        }
    }

    fn packet_of(encoded_len: usize) -> Raw {
        Raw((0..encoded_len - 1).map(|i| (i * 7 % 251) as u8).collect())
    }

    fn read_all(encoder: &mut PacketEncoder, threshold: CompressionThreshold) -> Vec<(i32, Bytes)> {
        let mut decoder = PacketDecoder::new();
        decoder.queue_bytes(encoder.take());
        let mut frames = Vec::new();
        while let Some(frame) = decoder.try_next_packet(threshold).unwrap() {
            frames.push((frame.id, frame.body));
        }
        frames
    }

    fn expected(packet: &Raw) -> (i32, Bytes) {
        (Raw::ID, Bytes::copy_from_slice(&packet.0))
    }

    #[test]
    fn a_packet_that_fails_to_encode_leaves_nothing_in_the_buffer() {
        let cases = [
            (
                -1,
                MAX_FRAME_BODY + 1,
                FrameError::FrameTooLarge {
                    len: MAX_FRAME_BODY + 1,
                },
            ),
            (
                256,
                MAX_UNCOMPRESSED_PACKET + 1,
                FrameError::PacketTooLarge {
                    len: MAX_UNCOMPRESSED_PACKET + 1,
                },
            ),
        ];
        for (threshold, encoded_len, error) in cases {
            let at = CompressionThreshold(threshold);
            let mut encoder = PacketEncoder::new();
            let first = packet_of(300);
            let last = packet_of(40);
            encoder.append_packet(&first, at).unwrap();
            let before = encoder.buf.clone();

            assert!(encoder.append_packet(&Failing, at).is_err());
            assert_eq!(encoder.buf, before, "threshold {threshold}");

            let refused = encoder
                .append_packet(&packet_of(encoded_len), at)
                .unwrap_err();
            assert!(
                matches!(&refused, PacketError::Frame(frame) if *frame == error),
                "threshold {threshold}: {refused:?}"
            );
            assert_eq!(encoder.buf, before, "threshold {threshold}");

            encoder.append_packet(&last, at).unwrap();
            assert_eq!(
                read_all(&mut encoder, at),
                [expected(&first), expected(&last)],
                "threshold {threshold}"
            );
        }
    }

    #[test]
    fn a_large_batch_does_not_stay_in_the_buffer() {
        let mut encoder = PacketEncoder::new();
        for packets in [3, 1] {
            for _ in 0..packets {
                encoder
                    .append_encoded(&[0; KEPT_CAPACITY / 2], CompressionThreshold(-1))
                    .unwrap();
            }
            drop(encoder.take());
        }
        encoder.buf.reserve(1);
        assert!(encoder.buf.capacity() <= KEPT_CAPACITY);
    }

    #[test]
    fn a_large_compressed_packet_does_not_stay_in_the_buffer() {
        let mut encoder = PacketEncoder::new();
        encoder
            .append_encoded(&[0; KEPT_CAPACITY * 2], CompressionThreshold(256))
            .unwrap();
        assert!(encoder.buf.len() <= KEPT_CAPACITY);
        assert!(encoder.buf.capacity() > KEPT_CAPACITY);
        drop(encoder.take());
        encoder.buf.reserve(1);
        assert!(encoder.buf.capacity() <= KEPT_CAPACITY);
    }

    #[test]
    fn a_small_batch_reuses_the_buffer() {
        let mut encoder = PacketEncoder::new();
        let mut pointers = Vec::new();
        for _ in 0..3 {
            encoder
                .append_encoded(&[0; 1024], CompressionThreshold(-1))
                .unwrap();
            let batch = encoder.take();
            assert!(encoder.buf.capacity() > 0);
            pointers.push(batch.as_ptr());
        }
        assert_eq!(pointers[1], pointers[2]);
    }
}
