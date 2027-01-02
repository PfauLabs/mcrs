use bytes::{BufMut, Bytes, BytesMut};
use flate2::Compress;
use thiserror::Error;
use tracing::warn;

use std::fmt::Display;
use std::ops::Range;
use std::{iter, mem};

use crate::frame::{
    DeflatedBody, FaultKind, FrameError, PacketHead, TransformFault, Translated, append_frame,
    append_headed_frame,
};
use crate::{BodyError, CompressionThreshold, Packet, PacketError, PacketUnpacker, RecordTooLong};
use mcrs_minecraft_wire::{Decode, Encode, VarInt};

#[derive(Default)]
pub struct PacketEncoder {
    framed: Vec<u8>,
    sealed: usize,
    compress: Option<Compress>,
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
        let mut packet = Vec::new();
        pkt.encode_with_id(&mut packet)
            .map_err(BodyError::of::<P>)?;
        self.append_encoded(&packet, threshold)?;
        Ok(())
    }

    pub fn append_encoded(
        &mut self,
        packet: &[u8],
        threshold: CompressionThreshold,
    ) -> Result<(), FrameError> {
        append_frame(&mut self.framed, packet, threshold, &mut self.compress)
    }

    pub fn deflate_body(&mut self, body: &[u8]) -> Result<DeflatedBody, FrameError> {
        DeflatedBody::deflate(body, &mut self.framed, &mut self.compress)
    }

    pub fn append_headed(
        &mut self,
        head: &PacketHead,
        body: &DeflatedBody,
    ) -> Result<(), FrameError> {
        append_headed_frame(&mut self.framed, head, body)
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
        self.compress = None;
    }

    pub fn reserve(&mut self, additional: usize) {
        self.framed.reserve(additional);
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
        if let Err(error) = self.write_packet_fallible(packet) {
            warn!(
                packet = P::NAME,
                state = ?P::STATE,
                side = ?P::SIDE,
                "a packet was not written: {error}"
            );
        }
    }

    fn write_packet_fallible<P>(&mut self, packet: &P) -> Result<(), Self::Error>
    where
        P: Packet + Encode;
}

pub const RECORD_LENGTH_BYTES: usize = size_of::<u32>();

pub fn write_record<P: Packet + Encode>(
    records: &mut BytesMut,
    packet: &P,
) -> Result<(), PacketError> {
    append_record(records, |records| {
        Ok(packet.encode_with_id(records).map_err(BodyError::of::<P>)?)
    })
}

pub fn write_headed_record(
    records: &mut BytesMut,
    head: &PacketHead,
    body: &[u8],
) -> Result<(), RecordTooLong> {
    append_record(records, |records| {
        records.extend_from_slice(head.bytes());
        records.extend_from_slice(body);
        Ok(())
    })
}

pub fn write_raw_record(records: &mut impl BufMut, packet: &[u8]) -> Result<(), RecordTooLong> {
    let length = u32::try_from(packet.len()).map_err(|_| RecordTooLong { len: packet.len() })?;
    records.put_u32(length);
    records.put_slice(packet);
    Ok(())
}

fn append_record<E: From<RecordTooLong>>(
    records: &mut BytesMut,
    write: impl FnOnce(&mut BytesMut) -> Result<(), E>,
) -> Result<(), E> {
    let start = records.len();
    records.put_u32(0);
    if let Err(error) = write(records) {
        records.truncate(start);
        return Err(error);
    }
    let body = records.len() - start - RECORD_LENGTH_BYTES;
    let Ok(length) = u32::try_from(body) else {
        records.truncate(start);
        return Err(RecordTooLong { len: body }.into());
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

const PACKED: CompressionThreshold = CompressionThreshold(0);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackedPacket {
    bytes: Bytes,
    packed_at: CompressionThreshold,
    unpacked_len: usize,
    id: i32,
}

impl PackedPacket {
    pub fn pack(
        packet: &[u8],
        threshold: CompressionThreshold,
        encoder: &mut PacketEncoder,
    ) -> Result<Self, FrameError> {
        let VarInt(id) = VarInt::decode(&mut &*packet).map_err(|_| FrameError::MalformedId)?;
        let (packed_at, bytes) = if threshold.is_on() {
            encoder.clear();
            encoder.append_encoded(packet, PACKED)?;
            let bytes = Bytes::copy_from_slice(encoder.framed());
            encoder.clear();
            (PACKED, bytes)
        } else {
            let mut framed = Vec::new();
            append_frame(&mut framed, packet, threshold, &mut None)?;
            (threshold, Bytes::from(framed))
        };
        Ok(Self {
            bytes,
            packed_at,
            unpacked_len: packet.len(),
            id,
        })
    }

    #[must_use]
    pub fn id(&self) -> i32 {
        self.id
    }

    #[must_use]
    pub fn bytes(&self) -> &Bytes {
        &self.bytes
    }

    #[must_use]
    pub fn packed_at(&self) -> CompressionThreshold {
        self.packed_at
    }

    #[must_use]
    pub fn unpacked_len(&self) -> usize {
        self.unpacked_len
    }

    #[must_use]
    pub fn serves(&self, threshold: CompressionThreshold) -> bool {
        if self.packed_at.is_on() {
            threshold.compresses(self.unpacked_len)
        } else {
            !threshold.is_on()
        }
    }

    pub fn unpack<'a>(&'a self, unpacker: &'a mut PacketUnpacker) -> Result<&'a [u8], FrameError> {
        unpacker.unpack(&self.bytes, self.packed_at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::{FrameError, MAX_FRAME_BODY, MAX_UNCOMPRESSED_PACKET};
    use crate::{ConnectionState, PacketDecoder, PacketSide};
    use mcrs_minecraft_wire::Sink;

    #[derive(Debug)]
    struct Raw(Vec<u8>);

    impl Packet for Raw {
        const ID: i32 = 0x2A;
        const NAME: &'static str = "Raw";
        const SIDE: PacketSide = PacketSide::Clientbound;
        const STATE: ConnectionState = ConnectionState::Game;
    }

    impl Encode for Raw {
        fn encode(&self, out: &mut impl Sink) -> mcrs_minecraft_wire::Result<()> {
            out.put(&self.0);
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
        fn encode(&self, out: &mut impl Sink) -> mcrs_minecraft_wire::Result<()> {
            out.put(&[1, 2, 3]);
            Err(mcrs_minecraft_wire::Error::invalid("refused after writing"))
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
}
