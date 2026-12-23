use bytes::{BufMut, Bytes, BytesMut};
use thiserror::Error;
use tracing::warn;

use std::fmt::Display;
use std::ops::Range;
use std::{iter, mem};

use crate::frame::{
    CompressedHeader, Compressor, FaultKind, FrameError, TransformFault, Translated, append_frame,
};
use crate::{CompressionThreshold, Encode, ErrorKind, Packet, PacketError};

#[derive(Default)]
pub struct PacketEncoder {
    compressed_header: Option<CompressedHeader>,
    framed: Vec<u8>,
    sealed: usize,
    compressor: Option<Compressor>,
}

impl PacketEncoder {
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn with_compressed_header(header: Option<CompressedHeader>) -> Self {
        Self {
            compressed_header: header,
            ..Self::default()
        }
    }

    #[must_use]
    pub fn compressed_header(&self) -> Option<CompressedHeader> {
        self.compressed_header
    }

    pub fn append_packet<P>(
        &mut self,
        pkt: &P,
        threshold: CompressionThreshold,
    ) -> Result<(), PacketError>
    where
        P: Packet + Encode,
    {
        let mut packet = Vec::new();
        pkt.encode_with_id(&mut packet)?;
        self.append_encoded(&packet, threshold)?;
        Ok(())
    }

    pub fn append_encoded(
        &mut self,
        packet: &[u8],
        threshold: CompressionThreshold,
    ) -> Result<(), FrameError> {
        self.append_with_header(packet, threshold, self.compressed_header)
    }

    pub fn append_with_header(
        &mut self,
        packet: &[u8],
        threshold: CompressionThreshold,
        header: Option<CompressedHeader>,
    ) -> Result<(), FrameError> {
        append_frame(
            &mut self.framed,
            packet,
            threshold,
            header,
            &mut self.compressor,
        )
    }

    pub fn framed(&self) -> &[u8] {
        &self.framed
    }

    pub fn seal(&mut self, encrypt: impl FnOnce(&mut [u8])) -> Range<usize> {
        let range = self.sealed..self.framed.len();
        encrypt(self.framed.get_mut(range.clone()).unwrap_or_default());
        self.sealed = range.end;
        range
    }

    pub fn append_framed(&mut self, frame: &[u8]) {
        self.framed.extend_from_slice(frame);
    }

    pub fn clear(&mut self) {
        self.framed.clear();
        self.sealed = 0;
    }

    pub fn release_compressor(&mut self) {
        self.compressor = None;
    }

    pub fn capacity(&self) -> usize {
        self.framed.capacity()
    }

    pub fn take(&mut self) -> Vec<u8> {
        self.sealed = 0;
        mem::take(&mut self.framed)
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

pub fn write_record<P: Packet + Encode>(records: &mut BytesMut, packet: &P) -> crate::Result<()> {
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

pub fn translate_records(
    records: Bytes,
    translated: &mut BytesMut,
    mut translate: impl FnMut(&[u8], &mut BytesMut) -> Result<Translated, TransformFault>,
) -> Result<Bytes, TransformFault> {
    let mut rebuilt: Option<BytesMut> = None;
    let mut start = 0;
    for packet in record_packets(&records) {
        let packet = packet?;
        let end = start + RECORD_LENGTH_BYTES + packet.len();
        translated.clear();
        match translate(packet, translated)? {
            Translated::Unchanged => {
                if let Some(rebuilt) = &mut rebuilt {
                    rebuilt.extend_from_slice(records.get(start..end).unwrap_or_default());
                }
            }
            Translated::Written => rebuilt
                .get_or_insert_with(|| BytesMut::from(records.get(..start).unwrap_or_default()))
                .extend_from_slice(translated),
        }
        start = end;
    }
    Ok(rebuilt.map_or(records, BytesMut::freeze))
}

#[derive(Copy, Clone, PartialEq, Eq, Debug, Error)]
#[error("a record does not hold its whole length")]
pub struct TruncatedRecord;

impl From<TruncatedRecord> for TransformFault {
    fn from(_: TruncatedRecord) -> Self {
        Self {
            id: -1,
            kind: FaultKind::Internal,
        }
    }
}

pub fn record_packets(records: &[u8]) -> impl Iterator<Item = Result<&[u8], TruncatedRecord>> {
    let mut rest = records;
    iter::from_fn(move || {
        if rest.is_empty() {
            return None;
        }
        let split = rest
            .split_first_chunk::<RECORD_LENGTH_BYTES>()
            .and_then(|(length, tail)| tail.split_at_checked(u32::from_be_bytes(*length) as usize));
        let (packet, tail) = split.unzip();
        rest = tail.unwrap_or_default();
        Some(packet.ok_or(TruncatedRecord))
    })
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;
    use crate::frame::{FrameError, MAX_FRAME_BODY, MAX_UNCOMPRESSED_PACKET, split_frame};
    use crate::{ConnectionState, PacketDecoder, PacketSide, VarInt};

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
        decoder.queue_bytes(BytesMut::from(encoder.framed()));
        encoder.clear();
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
            let before = encoder.framed.clone();

            assert!(encoder.append_packet(&Failing, at).is_err());
            assert_eq!(encoder.framed, before, "threshold {threshold}");

            let refused = encoder
                .append_packet(&packet_of(encoded_len), at)
                .unwrap_err();
            assert!(
                matches!(&refused, PacketError::Frame(frame) if *frame == error),
                "threshold {threshold}: {refused:?}"
            );
            assert_eq!(encoder.framed, before, "threshold {threshold}");

            encoder.append_packet(&last, at).unwrap();
            assert_eq!(
                read_all(&mut encoder, at),
                [expected(&first), expected(&last)],
                "threshold {threshold}"
            );
        }
    }

    fn size_and_last_byte(packet: &[u8], header: &mut Vec<u8>) {
        header.extend_from_slice(&(packet.len() as u32).to_be_bytes());
        header.extend(packet.last());
    }

    fn frame_bodies(encoder: &mut PacketEncoder) -> Vec<Bytes> {
        let mut framed = BytesMut::from(&encoder.take()[..]);
        std::iter::from_fn(|| split_frame(&mut framed).ok()).collect()
    }

    #[test]
    fn frame_012_a_header_stands_between_the_data_length_and_the_stream() {
        let threshold = CompressionThreshold(256);
        let sizes = [255, 256, 40, 5000];
        let mut game = PacketEncoder::new();
        let mut with_header = PacketEncoder::with_compressed_header(Some(size_and_last_byte));
        let mut with_empty_header = PacketEncoder::with_compressed_header(Some(|_, _| {}));
        for size in sizes {
            for encoder in [&mut game, &mut with_header, &mut with_empty_header] {
                encoder.append_packet(&packet_of(size), threshold).unwrap();
            }
        }
        assert_eq!(with_empty_header.framed(), game.framed());

        let expected: Vec<Bytes> = frame_bodies(&mut game)
            .into_iter()
            .zip(sizes)
            .map(|(body, size)| {
                if size < 256 {
                    return body;
                }
                let (data_length, stream) = body.split_at(VarInt(size as i32).written_size());
                let last = *packet_of(size).0.last().unwrap();
                let header = [&(size as u32).to_be_bytes()[..], &[last]].concat();
                [data_length, &header, stream].concat().into()
            })
            .collect();
        assert_eq!(frame_bodies(&mut with_header), expected);
    }

    #[test]
    fn frame_012_a_header_that_makes_the_frame_too_large_leaves_the_buffer_unchanged() {
        let threshold = CompressionThreshold(256);
        let mut encoder = PacketEncoder::with_compressed_header(Some(|packet, header| {
            if packet.len() > 300 {
                header.resize(MAX_FRAME_BODY, 0);
            }
        }));
        encoder.append_packet(&packet_of(300), threshold).unwrap();
        let before = encoder.framed.clone();

        let refused = encoder.append_encoded(&packet_of(400).0, threshold);
        assert!(
            matches!(refused, Err(FrameError::FrameTooLarge { len }) if len > MAX_FRAME_BODY),
            "{refused:?}"
        );
        assert_eq!(encoder.framed, before);
    }
}
