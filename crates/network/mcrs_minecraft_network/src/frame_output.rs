use std::collections::VecDeque;
use std::io::{self, IoSlice};
use std::ops::Range;

use bytes::{Buf, Bytes};
use mcrs_minecraft_cipher::{StreamEncryptor, StreamKey};
use mcrs_minecraft_protocol::frame::{DeflatedBody, FrameError, MAX_FRAME_BODY, PacketHead};
use mcrs_minecraft_protocol::{CompressionThreshold, Decode, Encode, PacketEncoder, VarInt};
use tokio::io::{AsyncWrite, AsyncWriteExt};

pub(crate) const POOLED_BATCH_BYTES: usize = 16 * 1024;

pub(crate) const POOLED_SOURCE_BYTES: usize = 16 * 1024;

pub type FrameHook = fn(frame: &CompressedFrame<'_>, body: &mut FrameBody);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CompressedFrame<'a> {
    pub id: VarInt,
    pub data_length: VarInt,
    pub stream: &'a [u8],
}

impl<'a> CompressedFrame<'a> {
    fn read(id: i32, frame: &'a [u8]) -> Option<Self> {
        let mut stream = frame;
        VarInt::decode(&mut stream).ok()?;
        let data_length = VarInt::decode(&mut stream).ok()?;
        (data_length.0 > 0).then_some(Self {
            id: VarInt(id),
            data_length,
            stream,
        })
    }
}

pub(crate) fn packet_id(packet: &[u8]) -> Option<i32> {
    let mut r = packet;
    VarInt::decode(&mut r).ok().map(|id| id.0)
}

#[derive(Clone, Debug)]
pub(crate) enum FrameIds {
    Same(i32),
    Each(Bytes),
}

impl FrameIds {
    pub(crate) fn same(&self) -> Option<i32> {
        match self {
            Self::Same(id) => Some(*id),
            Self::Each(_) => None,
        }
    }

    pub(crate) fn next(&mut self) -> Option<i32> {
        match self {
            Self::Same(id) => Some(*id),
            Self::Each(ids) => {
                let mut rest = &ids[..];
                let id = VarInt::decode(&mut rest).ok()?;
                let read = ids.len().saturating_sub(rest.len());
                ids.advance(read);
                Some(id.0)
            }
        }
    }
}

#[derive(Debug, Default)]
pub struct FrameBody {
    own: Vec<u8>,
    streams: Vec<usize>,
}

impl FrameBody {
    pub fn bytes(&mut self, bytes: &[u8]) {
        self.own.extend_from_slice(bytes);
    }

    pub fn var_int(&mut self, value: VarInt) {
        let mut bytes = [0; VarInt::MAX_SIZE];
        if value.encode(&mut bytes[..]).is_ok() {
            self.bytes(bytes.get(..value.written_size()).unwrap_or_default());
        }
    }

    pub fn stream(&mut self) {
        self.streams.push(self.own.len());
    }

    fn lay_out(
        &mut self,
        hook: FrameHook,
        frame: &CompressedFrame<'_>,
        chunks: &mut FrameChunks,
        append_stream: impl Fn(&mut FrameChunks),
    ) -> Result<(), FrameError> {
        self.own.clear();
        self.streams.clear();
        hook(frame, self);
        let end = self.own.len();
        let streams = self.streams.len().saturating_mul(frame.stream.len());
        let len = end.saturating_add(streams);
        if len == 0 {
            return Err(FrameError::ZeroLength);
        }
        let length = i32::try_from(len)
            .ok()
            .filter(|_| len <= MAX_FRAME_BODY)
            .ok_or(FrameError::FrameTooLarge { len })?;
        self.var_int(VarInt(length));
        let (own, length) = self.own.split_at_checked(end).unwrap_or_default();
        chunks.append(length);
        let mut start = 0;
        for &stream in &self.streams {
            chunks.append(own.get(start..stream).unwrap_or_default());
            append_stream(chunks);
            start = stream;
        }
        chunks.append(own.get(start..).unwrap_or_default());
        Ok(())
    }
}

pub(crate) struct Hooked {
    hook: FrameHook,
    scratch: Option<Box<HookScratch>>,
}

#[derive(Default)]
struct HookScratch {
    body: FrameBody,
    encoder: PacketEncoder,
}

impl HookScratch {
    fn lay_out_encoded(
        &mut self,
        hook: FrameHook,
        chunks: &mut FrameChunks,
        id: i32,
    ) -> Result<(), FrameError> {
        let frame = CompressedFrame::read(id, self.encoder.framed())
            .ok_or(FrameError::MalformedDataLength)?;
        self.body.lay_out(hook, &frame, chunks, |chunks| {
            chunks.append(frame.stream);
        })
    }
}

impl Hooked {
    pub(crate) fn new(hook: FrameHook) -> Self {
        Self {
            hook,
            scratch: None,
        }
    }

    pub(crate) fn append_packet(
        &mut self,
        chunks: &mut FrameChunks,
        packet: &[u8],
        compression: CompressionThreshold,
    ) -> Result<(), FrameError> {
        if !compression.compresses(packet.len()) {
            return chunks.append_packet(packet, compression);
        }
        let scratch = self.scratch.get_or_insert_default();
        scratch.encoder.clear();
        scratch.encoder.append_encoded(packet, compression)?;
        let id = packet_id(packet).ok_or(FrameError::MalformedId)?;
        scratch.lay_out_encoded(self.hook, chunks, id)
    }

    pub(crate) fn append_headed(
        &mut self,
        chunks: &mut FrameChunks,
        head: &PacketHead,
        body: &DeflatedBody,
    ) -> Result<(), FrameError> {
        let scratch = self.scratch.get_or_insert_default();
        scratch.encoder.clear();
        scratch.encoder.append_headed(head, body)?;
        scratch.lay_out_encoded(self.hook, chunks, head.id())
    }

    pub(crate) fn append_shared(
        &mut self,
        chunks: &mut FrameChunks,
        mut frames: Bytes,
        mut ids: FrameIds,
        compression: CompressionThreshold,
    ) -> Result<(), FrameError> {
        while !frames.is_empty() {
            let frame = first_frame(&mut frames)?;
            let id = ids.next().ok_or(FrameError::MalformedLength)?;
            self.append_shared_frame(chunks, frame, id, compression)?;
        }
        Ok(())
    }

    fn append_shared_frame(
        &mut self,
        chunks: &mut FrameChunks,
        shared: Bytes,
        id: i32,
        compression: CompressionThreshold,
    ) -> Result<(), FrameError> {
        let compressed = compression
            .is_on()
            .then(|| CompressedFrame::read(id, &shared))
            .flatten();
        let Some(frame) = compressed else {
            chunks.push_shared(shared);
            return Ok(());
        };
        let scratch = self.scratch.get_or_insert_default();
        scratch.body.lay_out(self.hook, &frame, chunks, |chunks| {
            chunks.push_shared(shared.slice_ref(frame.stream));
        })
    }

    pub(crate) fn release_compressor(&mut self) {
        if let Some(scratch) = &mut self.scratch {
            scratch.encoder.release_compressor();
        }
    }

    pub(crate) fn release_scratch(&mut self) {
        self.scratch = None;
    }

    #[cfg(test)]
    pub(crate) fn holds_scratch(&self) -> bool {
        self.scratch.is_some()
    }
}

fn first_frame(frames: &mut Bytes) -> Result<Bytes, FrameError> {
    let mut body = &frames[..];
    let length = VarInt::decode(&mut body).map_err(|_| FrameError::MalformedLength)?;
    let head = frames.len().saturating_sub(body.len());
    let end = usize::try_from(length.0)
        .ok()
        .map(|length| head.saturating_add(length))
        .filter(|end| *end <= frames.len())
        .ok_or(FrameError::MalformedLength)?;
    Ok(frames.split_to(end))
}

enum WireChunk {
    Framed(Range<usize>),
    Shared(Bytes),
}

impl WireChunk {
    fn bytes<'a>(&'a self, framed: &'a [u8]) -> &'a [u8] {
        match self {
            Self::Framed(range) => framed.get(range.clone()).unwrap_or_default(),
            Self::Shared(frame) => frame,
        }
    }
}

struct Unsent<'a, S> {
    framed: &'a [u8],
    chunks: &'a mut VecDeque<WireChunk>,
    sent: S,
}

impl<S: FnMut(usize)> Buf for Unsent<'_, S> {
    fn remaining(&self) -> usize {
        self.chunks
            .iter()
            .map(|chunk| chunk.bytes(self.framed).len())
            .sum()
    }

    fn has_remaining(&self) -> bool {
        !self.chunks.is_empty()
    }

    fn chunk(&self) -> &[u8] {
        self.chunks
            .front()
            .map_or(&[], |chunk| chunk.bytes(self.framed))
    }

    fn chunks_vectored<'a>(&'a self, slices: &mut [IoSlice<'a>]) -> usize {
        slices
            .iter_mut()
            .zip(self.chunks.iter())
            .map(|(slice, chunk)| *slice = IoSlice::new(chunk.bytes(self.framed)))
            .count()
    }

    fn advance(&mut self, mut written: usize) {
        (self.sent)(written);
        while let Some(chunk) = self.chunks.front_mut() {
            let len = chunk.bytes(self.framed).len();
            if written < len {
                match chunk {
                    WireChunk::Framed(range) => range.start = range.start.saturating_add(written),
                    WireChunk::Shared(frame) => frame.advance(written),
                }
                return;
            }
            written = written.saturating_sub(len);
            self.chunks.pop_front();
        }
    }
}

pub(crate) struct FrameChunks {
    pub(crate) encoder: Option<Box<PacketEncoder>>,
    cipher: Option<Box<StreamEncryptor>>,
    chunks: VecDeque<WireChunk>,
}

impl FrameChunks {
    pub(crate) fn new(encoder: PacketEncoder) -> Self {
        Self {
            encoder: Some(Box::new(encoder)),
            cipher: None,
            chunks: VecDeque::new(),
        }
    }

    pub(crate) fn with_cipher(mut self, cipher: Option<StreamEncryptor>) -> Self {
        self.cipher = cipher.map(Box::new);
        self
    }

    pub(crate) fn switch_cipher(&mut self, key: &StreamKey) {
        self.close_framed();
        self.cipher
            .get_or_insert_with(|| Box::new(StreamEncryptor::new(key)));
    }

    fn encoder(&mut self) -> &mut PacketEncoder {
        self.encoder.get_or_insert_default()
    }

    fn framed(encoder: Option<&PacketEncoder>) -> &[u8] {
        encoder.map_or(&[], PacketEncoder::framed)
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = &[u8]> {
        let framed = Self::framed(self.encoder.as_deref());
        self.chunks.iter().map(move |chunk| chunk.bytes(framed))
    }

    pub(crate) fn clear(&mut self) {
        self.chunks.clear();
        self.clear_framed();
    }

    pub(crate) async fn write_to<W: AsyncWrite + Unpin>(
        &mut self,
        writer: &mut W,
        sent: impl FnMut(usize),
    ) -> io::Result<()> {
        let mut unsent = Unsent {
            framed: Self::framed(self.encoder.as_deref()),
            chunks: &mut self.chunks,
            sent,
        };
        writer.write_all_buf(&mut unsent).await?;
        self.clear_framed();
        Ok(())
    }

    fn clear_framed(&mut self) {
        if let Some(encoder) = &mut self.encoder {
            encoder.clear();
        }
    }

    pub(crate) fn release_buffers(&mut self) {
        self.encoder = None;
    }

    pub(crate) fn reserve(&mut self, bytes: usize) {
        self.encoder().reserve(bytes);
    }

    pub(crate) fn is_encrypted(&self) -> bool {
        self.cipher.is_some()
    }

    pub(crate) fn shrink_to(&mut self, chunks: usize) {
        self.chunks.shrink_to(chunks);
    }

    pub(crate) fn end_batch(&mut self) {
        self.close_framed();
        if let Some(encoder) = &mut self.encoder {
            encoder.release_compressor();
        }
    }

    pub(crate) fn append_uncompressed(
        &mut self,
        packet: &[u8],
        compression: CompressionThreshold,
    ) -> Result<(), FrameError> {
        let never = if compression.is_on() {
            CompressionThreshold(i32::MAX)
        } else {
            compression
        };
        self.append_packet(packet, never)
    }

    pub(crate) fn append_packet(
        &mut self,
        packet: &[u8],
        compression: CompressionThreshold,
    ) -> Result<(), FrameError> {
        self.encoder().append_encoded(packet, compression)
    }

    pub(crate) fn append_headed(
        &mut self,
        head: &PacketHead,
        body: &DeflatedBody,
    ) -> Result<(), FrameError> {
        self.encoder().append_headed(head, body)
    }

    fn append(&mut self, bytes: &[u8]) {
        self.encoder().append_framed(bytes);
    }

    pub(crate) fn push_shared(&mut self, frame: Bytes) {
        if self.is_encrypted() {
            self.append(&frame);
        } else {
            self.close_framed();
            self.chunks.push_back(WireChunk::Shared(frame));
        }
    }

    fn close_framed(&mut self) {
        let Self {
            encoder: Some(encoder),
            cipher,
            ..
        } = self
        else {
            return;
        };
        let range = encoder.seal(|bytes| {
            if let Some(cipher) = cipher {
                cipher.encrypt(bytes);
            }
        });
        if !range.is_empty() {
            self.chunks.push_back(WireChunk::Framed(range));
        }
    }
}

#[cfg(test)]
mod tests {
    use mcrs_minecraft_cipher::StreamDecryptor;

    use super::*;

    const COMPRESSION: CompressionThreshold = CompressionThreshold(256);

    fn id_first(frame: &CompressedFrame<'_>, body: &mut FrameBody) {
        body.var_int(frame.data_length);
        body.var_int(frame.id);
        body.stream();
        body.bytes(b"end");
    }

    fn packet(id: i32, len: usize) -> Vec<u8> {
        let mut packet = Vec::new();
        VarInt(id).encode(&mut packet).unwrap();
        packet.resize(len, 7);
        packet
    }

    fn encoded(packet: &[u8]) -> Bytes {
        let mut encoder = PacketEncoder::new();
        encoder.append_encoded(packet, COMPRESSION).unwrap();
        encoder.take().into()
    }

    fn headed(head: &PacketHead, body: &[u8]) -> Bytes {
        let mut encoder = PacketEncoder::new();
        let deflated = encoder.deflate_body(body).unwrap();
        encoder.append_headed(head, &deflated).unwrap();
        encoder.take().into()
    }

    fn with_id_first(id: i32, packet: &[u8]) -> Vec<u8> {
        with_id_first_of(id, packet.len(), &encoded(packet))
    }

    fn with_id_first_of(id: i32, len: usize, frame: &[u8]) -> Vec<u8> {
        let stream = CompressedFrame::read(id, frame).unwrap().stream;
        let mut body = Vec::new();
        VarInt(i32::try_from(len).unwrap())
            .encode(&mut body)
            .unwrap();
        VarInt(id).encode(&mut body).unwrap();
        body.extend_from_slice(stream);
        body.extend_from_slice(b"end");
        let mut wire = PacketEncoder::new();
        wire.append_encoded(&body, CompressionThreshold(-1))
            .unwrap();
        wire.take()
    }

    #[test]
    fn frame_012_a_hook_lays_out_own_and_shared_compressed_frames() {
        let id = 200;
        let large = packet(id, 5000);
        let small = packet(id, 40);
        let head = PacketHead::new(id, VarInt(130));
        let line = vec![9; 3000];
        let shared = headed(&head, &line);
        let expected = [
            with_id_first(id, &large),
            encoded(&small).to_vec(),
            with_id_first(id, &large),
            encoded(&small).to_vec(),
            with_id_first_of(id, head.bytes().len() + line.len(), &shared),
        ]
        .concat();
        let key = StreamKey::new([7; 16], [9; 16]);
        for cipher in [None, Some(StreamEncryptor::new(&key))] {
            let encrypted = cipher.is_some();
            let mut chunks = FrameChunks::new(PacketEncoder::new()).with_cipher(cipher);
            let mut output = Hooked::new(id_first);
            for packet in [&large, &small] {
                output
                    .append_packet(&mut chunks, packet, COMPRESSION)
                    .unwrap();
            }
            for packet in [&large, &small] {
                output
                    .append_shared(
                        &mut chunks,
                        encoded(packet),
                        FrameIds::Same(id),
                        COMPRESSION,
                    )
                    .unwrap();
            }
            output
                .append_headed(
                    &mut chunks,
                    &head,
                    &PacketEncoder::new().deflate_body(&line).unwrap(),
                )
                .unwrap();
            chunks.end_batch();
            let mut wire = chunks.iter().collect::<Vec<_>>().concat();
            if encrypted {
                StreamDecryptor::new(&key).decrypt(&mut wire);
            }
            assert_eq!(wire, expected, "encrypted: {encrypted}");
        }
    }

    #[test]
    fn frame_012_the_stream_of_a_shared_frame_is_not_copied() {
        let shared = encoded(&packet(1, 5000));
        let stream = CompressedFrame::read(1, &shared).unwrap().stream;
        let mut chunks = FrameChunks::new(PacketEncoder::new());
        Hooked::new(id_first)
            .append_shared(&mut chunks, shared.clone(), FrameIds::Same(1), COMPRESSION)
            .unwrap();
        assert!(chunks.iter().any(|chunk| std::ptr::eq(chunk, stream)));
    }

    #[test]
    fn frame_012_a_body_of_a_wrong_size_is_refused_and_writes_nothing() {
        let hooks: [(FrameHook, FrameError); 2] = [
            (|_, _| {}, FrameError::ZeroLength),
            (
                |_, body| body.bytes(&vec![0; MAX_FRAME_BODY + 1]),
                FrameError::FrameTooLarge {
                    len: MAX_FRAME_BODY + 1,
                },
            ),
        ];
        for (hook, error) in hooks {
            let mut chunks = FrameChunks::new(PacketEncoder::new());
            let mut output = Hooked::new(hook);
            let packet = packet(1, 5000);
            assert_eq!(
                output.append_packet(&mut chunks, &packet, COMPRESSION),
                Err(error)
            );
            assert_eq!(
                output.append_shared(
                    &mut chunks,
                    encoded(&packet),
                    FrameIds::Same(1),
                    COMPRESSION
                ),
                Err(error)
            );
            chunks.end_batch();
            assert_eq!(chunks.iter().count(), 0);
        }
    }

    #[test]
    fn a_write_that_stops_anywhere_continues_at_the_next_byte() {
        let framed: Vec<u8> = (0..10).collect();
        let shared = Bytes::from_static(&[100, 101, 102]);
        let expected = [&framed[..4], &shared, &framed[4..], &shared].concat();
        for step in 1..=expected.len() {
            let mut chunks = VecDeque::from([
                WireChunk::Framed(0..4),
                WireChunk::Shared(shared.clone()),
                WireChunk::Framed(4..10),
                WireChunk::Shared(shared.clone()),
            ]);
            let mut unsent = Unsent {
                framed: &framed,
                chunks: &mut chunks,
                sent: |_| {},
            };
            let mut sent = Vec::new();
            while unsent.has_remaining() {
                let mut slices = [IoSlice::new(&[]); 3];
                let filled = unsent.chunks_vectored(&mut slices);
                let ready: Vec<u8> = slices[..filled]
                    .iter()
                    .flat_map(|slice| slice.iter())
                    .copied()
                    .collect();
                let written = step.min(ready.len());
                sent.extend_from_slice(&ready[..written]);
                unsent.advance(written);
            }
            assert_eq!(sent, expected, "step {step}");
        }
    }
}
