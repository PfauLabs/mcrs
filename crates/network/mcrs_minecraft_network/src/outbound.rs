use std::collections::VecDeque;
use std::io::IoSlice;
use std::ops::Range;
use std::{io, iter, mem};

use bytes::{Buf, Bytes, BytesMut};
use mcrs_minecraft_cipher::{StreamEncryptor, StreamKey};
use mcrs_minecraft_protocol::common::KeepAlive;
use mcrs_minecraft_protocol::frame::{
    Budget, CloseClass, FrameTransform, Identity, TransformFault, Translated,
};
use mcrs_minecraft_protocol::{
    CompressionThreshold, ConnectionState, Decode, Encode, EndpointProfile, Packet, PacketEncoder,
    RECORD_LENGTH_BYTES, SwitchMode, VarInt, configuration, game, login, login_26_3, write_record,
};
use tokio::io::{AsyncWrite, AsyncWriteExt};
use tracing::warn;

use crate::session_end::{DisconnectBodies, EndReason};

pub const MAX_QUEUED_BYTES_PER_SOCKET: usize = 4 * 1024 * 1024;

#[derive(Debug)]
enum OutboundPart {
    Packets(Bytes),
    Shared(Bytes),
    Framed { frame: Bytes, packet: Bytes },
    Compression(CompressionThreshold),
    Cipher(StreamKey),
    LoginAcknowledged,
    End(CloseClass),
}

impl OutboundPart {
    fn len(&self) -> usize {
        match self {
            Self::Packets(bytes) | Self::Shared(bytes) | Self::Framed { frame: bytes, .. } => {
                bytes.len()
            }
            Self::Compression(_) | Self::Cipher(_) | Self::LoginAcknowledged | Self::End(_) => 0,
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct OutboundBatch {
    parts: Vec<OutboundPart>,
    bytes: usize,
}

impl OutboundBatch {
    pub(crate) fn bytes(&self) -> usize {
        self.bytes
    }

    fn push(&mut self, part: OutboundPart) {
        self.bytes = self.bytes.saturating_add(part.len());
        self.parts.push(part);
    }
}

const DEFERRED_BATCH_BYTES: usize = 64 * 1024;

const SHARED_BLOCK_BATCH_BYTES: usize = 16 * 1024;

pub(crate) const KEPT_WHILE_IDLE: usize = 16 * 1024;

const PARTS_KEPT_WHILE_IDLE: usize = 16;

#[derive(Debug)]
pub(crate) enum AppendError {
    Encode(mcrs_minecraft_protocol::Error),
    Transform(TransformFault),
}

pub struct FrameBuffers<T: FrameTransform> {
    translated: BytesMut,
    translation: T::Buffers,
}

impl<T: FrameTransform> Default for FrameBuffers<T> {
    fn default() -> Self {
        Self {
            translated: BytesMut::new(),
            translation: T::Buffers::default(),
        }
    }
}

impl<T: FrameTransform> FrameBuffers<T> {
    fn capacity(&self) -> usize {
        let Self {
            translated,
            translation,
        } = self;
        translated
            .capacity()
            .saturating_add(T::capacity(translation))
    }
}

#[derive(Default)]
pub(crate) struct WriterQueue<T = Identity> {
    records: BytesMut,
    open: OutboundBatch,
    closed: VecDeque<OutboundBatch>,
    deferred: VecDeque<OutboundPart>,
    deferred_bytes: usize,
    compression: CompressionThreshold,
    transform: T,
}

impl<T: FrameTransform> WriterQueue<T> {
    pub(crate) fn new(compression: CompressionThreshold, transform: T) -> Self {
        Self {
            records: BytesMut::new(),
            open: OutboundBatch::default(),
            closed: VecDeque::new(),
            deferred: VecDeque::new(),
            deferred_bytes: 0,
            compression,
            transform,
        }
    }

    pub(crate) fn compression(&self) -> CompressionThreshold {
        self.compression
    }

    pub(crate) fn append<P: Packet + Encode>(
        &mut self,
        packet: &P,
        buffers: &mut FrameBuffers<T>,
    ) -> Result<(), AppendError> {
        let FrameBuffers {
            translated,
            translation,
        } = buffers;
        let start = self.records.len();
        write_record(&mut self.records, packet).map_err(AppendError::Encode)?;
        translated.clear();
        let encoded = self
            .records
            .get(start + RECORD_LENGTH_BYTES..)
            .unwrap_or_default();
        match self.transform.outbound(encoded, translated, translation) {
            Ok(Translated::Unchanged) => {}
            Ok(Translated::Written) => {
                self.records.truncate(start);
                self.records.extend_from_slice(translated);
            }
            Err(fault) => {
                self.records.truncate(start);
                return Err(AppendError::Transform(fault));
            }
        }
        self.bound_records();
        Ok(())
    }

    fn bound_records(&mut self) {
        if self.records.len() >= MAX_QUEUED_BYTES_PER_SOCKET {
            self.close_records();
        }
    }

    pub(crate) fn append_translation(
        &mut self,
        packet: &[u8],
        buffers: &mut FrameBuffers<T>,
    ) -> Result<Translated, TransformFault> {
        let start = self.records.len();
        let translated =
            self.transform
                .outbound(packet, &mut self.records, &mut buffers.translation);
        if translated != Ok(Translated::Written) {
            self.records.truncate(start);
        }
        self.bound_records();
        translated
    }

    pub(crate) fn frames_unchanged(&self) -> bool {
        self.transform.frames_unchanged()
    }

    pub(crate) fn append_shared(&mut self, packet: Bytes) {
        self.close_records();
        self.push(OutboundPart::Shared(packet));
    }

    pub(crate) fn take_inbound_fact(&mut self) -> Option<Bytes> {
        self.transform.take_inbound_fact()
    }

    pub(crate) fn append_records(
        &mut self,
        records: Bytes,
        buffers: &mut FrameBuffers<T>,
    ) -> Result<usize, TransformFault> {
        let records = self.translate(records, buffers)?;
        if records.is_empty() {
            return Ok(0);
        }
        let count = packets(&records).count();
        self.close_records();
        self.push(OutboundPart::Packets(records));
        Ok(count)
    }

    pub(crate) fn append_framed(&mut self, frame: Bytes, packet: Bytes) {
        self.close_records();
        self.push(OutboundPart::Framed { frame, packet });
    }

    pub(crate) fn append_deferred(
        &mut self,
        records: Bytes,
        buffers: &mut FrameBuffers<T>,
    ) -> Result<usize, TransformFault> {
        let records = self.translate(records, buffers)?;
        if records.is_empty() {
            return Ok(0);
        }
        let count = packets(&records).count();
        self.deferred_bytes = self.deferred_bytes.saturating_add(records.len());
        self.deferred.push_back(OutboundPart::Packets(records));
        Ok(count)
    }

    pub(crate) fn end(&mut self, class: CloseClass) {
        self.fence();
        self.push(OutboundPart::End(class));
        self.close();
    }

    fn translate(
        &mut self,
        records: Bytes,
        buffers: &mut FrameBuffers<T>,
    ) -> Result<Bytes, TransformFault> {
        let FrameBuffers {
            translated,
            translation,
        } = buffers;
        let mut rebuilt: Option<BytesMut> = None;
        let mut offset = 0;
        for record in record_slices(&records) {
            translated.clear();
            let encoded = record.get(RECORD_LENGTH_BYTES..).unwrap_or_default();
            match self.transform.outbound(encoded, translated, translation)? {
                Translated::Unchanged => {
                    if let Some(rebuilt) = &mut rebuilt {
                        rebuilt.extend_from_slice(record);
                    }
                }
                Translated::Written => rebuilt
                    .get_or_insert_with(|| {
                        BytesMut::from(records.get(..offset).unwrap_or_default())
                    })
                    .extend_from_slice(translated),
            }
            offset = offset.saturating_add(record.len());
        }
        Ok(rebuilt.map_or(records, BytesMut::freeze))
    }
}

impl<T> WriterQueue<T> {
    pub(crate) fn fence(&mut self) {
        self.close_records();
        while let Some(part) = self.deferred.pop_front() {
            self.push(part);
        }
        self.deferred_bytes = 0;
        self.deferred.shrink_to(PARTS_KEPT_WHILE_IDLE);
    }

    pub(crate) fn switch_compression(&mut self, threshold: CompressionThreshold) {
        self.fence();
        self.compression = threshold;
        self.close_records();
        self.push(OutboundPart::Compression(threshold));
    }

    pub(crate) fn login_acknowledged(&mut self) {
        self.close_records();
        self.push(OutboundPart::LoginAcknowledged);
    }

    pub(crate) fn switch_cipher(&mut self, key: StreamKey) {
        self.fence();
        self.close_records();
        self.push(OutboundPart::Cipher(key));
    }

    pub(crate) fn close(&mut self) {
        self.close_records();
        if !self.open.parts.is_empty() {
            self.closed.push_back(mem::take(&mut self.open));
        }
    }

    pub(crate) fn pop(&mut self) -> Option<OutboundBatch> {
        if let Some(batch) = self.closed.pop_front() {
            return Some(batch);
        }
        let mut batch = OutboundBatch::default();
        while let Some(part) = self.deferred.pop_front() {
            if batch.bytes > 0 && batch.bytes.saturating_add(part.len()) > DEFERRED_BATCH_BYTES {
                self.deferred.push_front(part);
                break;
            }
            self.deferred_bytes = self.deferred_bytes.saturating_sub(part.len());
            batch.push(part);
        }
        if self.deferred.is_empty() {
            self.deferred.shrink_to(PARTS_KEPT_WHILE_IDLE);
        }
        (!batch.parts.is_empty()).then_some(batch)
    }

    pub(crate) fn discard(&mut self) {
        self.closed.clear();
        self.deferred.clear();
        self.deferred_bytes = 0;
    }

    pub(crate) fn take_rest(&mut self) -> VecDeque<OutboundBatch> {
        iter::from_fn(|| self.pop()).collect()
    }

    pub(crate) fn push_front(&mut self, batch: OutboundBatch) {
        self.closed.push_front(batch);
    }

    pub(crate) fn closed_bytes(&self) -> usize {
        self.closed
            .iter()
            .fold(self.deferred_bytes, |total, batch| {
                total.saturating_add(batch.bytes())
            })
    }

    fn close_records(&mut self) {
        if !self.records.is_empty() {
            let records = if self.records.len() > SHARED_BLOCK_BATCH_BYTES {
                Bytes::copy_from_slice(&mem::take(&mut self.records))
            } else {
                self.records.split().freeze()
            };
            self.push(OutboundPart::Packets(records));
        }
    }

    fn push(&mut self, part: OutboundPart) {
        if self.open.bytes > 0
            && self.open.bytes.saturating_add(part.len()) > MAX_QUEUED_BYTES_PER_SOCKET
        {
            self.closed.push_back(mem::take(&mut self.open));
        }
        self.open.push(part);
    }
}

fn record_slices(records: &[u8]) -> impl Iterator<Item = &[u8]> {
    let mut rest = records;
    iter::from_fn(move || {
        let (length, _) = rest.split_first_chunk::<RECORD_LENGTH_BYTES>()?;
        let end = RECORD_LENGTH_BYTES.checked_add(u32::from_be_bytes(*length) as usize)?;
        let (record, tail) = rest.split_at_checked(end)?;
        rest = tail;
        Some(record)
    })
}

fn packets(records: &[u8]) -> impl Iterator<Item = &[u8]> {
    record_slices(records).filter_map(|record| record.get(RECORD_LENGTH_BYTES..))
}

fn packet_id(packet: &[u8]) -> Option<i32> {
    let mut r = packet;
    VarInt::decode(&mut r).ok().map(|id| id.0)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WirePhase {
    Login,
    Acknowledgement,
    Configuration,
    Entry,
    Game,
}

impl WirePhase {
    pub(crate) fn after(self, id: i32, ids: PhaseIds) -> Self {
        match (self, ids.switch_mode) {
            (Self::Login, SwitchMode::Immediate)
                if id == login_26_3::ClientboundLoginFinished::ID =>
            {
                Self::Configuration
            }
            (Self::Login, SwitchMode::Acknowledged)
                if id == login::ClientboundLoginFinished::ID =>
            {
                Self::Acknowledgement
            }
            (Self::Acknowledgement, _) => Self::Configuration,
            (Self::Configuration, _) if id == ids.finish_configuration => Self::Entry,
            (Self::Entry | Self::Game, _) if id == ids.start_configuration => Self::Configuration,
            (Self::Entry, _) => Self::Game,
            (phase, _) => phase,
        }
    }

    pub(crate) fn state(self) -> Option<ConnectionState> {
        match self {
            Self::Login => Some(ConnectionState::Login),
            Self::Acknowledgement => None,
            Self::Configuration => Some(ConnectionState::Configuration),
            Self::Entry | Self::Game => Some(ConnectionState::Game),
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct PhaseIds {
    switch_mode: SwitchMode,
    finish_configuration: i32,
    start_configuration: i32,
}

impl PhaseIds {
    fn of(profile: &EndpointProfile) -> Self {
        Self {
            switch_mode: profile.switch_mode(),
            finish_configuration: profile.finish_configuration(),
            start_configuration: profile.start_configuration(),
        }
    }

    pub(crate) fn untranslated(profile: &EndpointProfile) -> Self {
        Self {
            switch_mode: profile.switch_mode(),
            ..Self::of(EndpointProfile::NATIVE)
        }
    }
}

struct Closer {
    bodies: DisconnectBodies,
    phase: WirePhase,
    ids: PhaseIds,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stop {
    Closed,
    Ended(EndReason),
}

enum WireChunk {
    Framed(Range<usize>),
    Shared(Bytes),
}

struct Unsent<'a> {
    framed: &'a [u8],
    chunks: &'a mut VecDeque<WireChunk>,
}

impl WireChunk {
    fn bytes<'a>(&'a self, framed: &'a [u8]) -> &'a [u8] {
        match self {
            Self::Framed(range) => framed.get(range.clone()).unwrap_or_default(),
            Self::Shared(frame) => frame,
        }
    }
}

impl Buf for Unsent<'_> {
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

pub(crate) struct FrameWriter<T: FrameTransform = Identity> {
    encoder: PacketEncoder,
    compression: CompressionThreshold,
    cipher: Option<StreamEncryptor>,
    transform: T,
    buffers: FrameBuffers<T>,
    chunks: VecDeque<WireChunk>,
    closer: Option<Closer>,
}

impl<T: FrameTransform> FrameWriter<T> {
    pub(crate) fn new(
        encoder: PacketEncoder,
        compression: CompressionThreshold,
        transform: T,
    ) -> Self {
        Self {
            encoder,
            compression,
            cipher: None,
            transform,
            buffers: FrameBuffers::default(),
            chunks: VecDeque::new(),
            closer: None,
        }
    }

    pub(crate) fn with_cipher(mut self, cipher: Option<StreamEncryptor>) -> Self {
        self.cipher = cipher;
        self
    }

    pub(crate) fn with_disconnect(
        mut self,
        bodies: Option<DisconnectBodies>,
        profile: &EndpointProfile,
    ) -> Self {
        self.closer = bodies.map(|bodies| Closer {
            bodies,
            phase: WirePhase::Login,
            ids: PhaseIds::of(profile),
        });
        self
    }

    pub(crate) fn phase(&self) -> Option<WirePhase> {
        self.closer.as_ref().map(|closer| closer.phase)
    }

    pub(crate) fn chunks(&self) -> impl Iterator<Item = &[u8]> {
        let framed = self.encoder.framed();
        self.chunks.iter().map(move |chunk| chunk.bytes(framed))
    }

    pub(crate) fn clear(&mut self) {
        self.chunks.clear();
        self.encoder.clear();
    }

    pub(crate) async fn write_to<W: AsyncWrite + Unpin>(
        &mut self,
        writer: &mut W,
    ) -> io::Result<()> {
        let mut unsent = Unsent {
            framed: self.encoder.framed(),
            chunks: &mut self.chunks,
        };
        writer.write_all_buf(&mut unsent).await?;
        self.encoder.clear();
        Ok(())
    }

    fn capacity(&self) -> usize {
        self.encoder
            .capacity()
            .saturating_add(self.buffers.capacity())
    }

    pub(crate) fn release_large_buffers(&mut self) {
        if self.capacity() > KEPT_WHILE_IDLE {
            drop(self.encoder.take());
            self.buffers = FrameBuffers::default();
        }
        self.chunks.shrink_to(PARTS_KEPT_WHILE_IDLE);
    }

    pub(crate) fn frame(&mut self, batch: OutboundBatch) -> Option<Stop> {
        let stop = self.frame_parts(batch);
        self.end_batch();
        stop
    }

    fn end_batch(&mut self) {
        self.close_framed();
        self.encoder.release_compressor();
    }

    fn frame_parts(&mut self, batch: OutboundBatch) -> Option<Stop> {
        for part in batch.parts {
            let stop = match part {
                OutboundPart::Packets(records) => {
                    packets(&records).find_map(|packet| self.append(packet))
                }
                OutboundPart::Shared(packet) => self.append(&packet),
                OutboundPart::Framed { frame, packet } => {
                    self.push_shared(frame);
                    self.observe(&packet);
                    None
                }
                OutboundPart::Compression(threshold) => {
                    self.compression = threshold;
                    None
                }
                OutboundPart::Cipher(key) => {
                    self.close_framed();
                    if self.cipher.is_none() {
                        self.cipher = Some(StreamEncryptor::new(&key));
                    }
                    None
                }
                OutboundPart::LoginAcknowledged => {
                    if let Some(closer) = &mut self.closer
                        && closer.phase == WirePhase::Acknowledgement
                    {
                        closer.phase = WirePhase::Configuration;
                    }
                    None
                }
                OutboundPart::End(class) => {
                    self.disconnect(class);
                    Some(Stop::Closed)
                }
            };
            if stop.is_some() {
                return stop;
            }
        }
        None
    }

    pub(crate) fn challenge(&mut self, payload: i64) -> Option<Stop> {
        let state = self.phase()?.state()?;
        let keep_alive = KeepAlive { payload };
        let FrameBuffers {
            translated: record,
            translation,
        } = &mut self.buffers;
        record.clear();
        let encoded = match state {
            ConnectionState::Configuration => {
                write_record(record, &configuration::ClientboundKeepAlive(keep_alive))
            }
            ConnectionState::Game => write_record(record, &game::ClientboundKeepAlive(keep_alive)),
            _ => return None,
        };
        if let Err(error) = encoded {
            warn!("the keep-alive could not be encoded: {error:#}");
            return None;
        }
        let native = record.get(RECORD_LENGTH_BYTES..).unwrap_or_default();
        let packet = self.transform.connection_packet(state, native, translation);
        let stop = match self.encoder.append_encoded(packet, self.compression) {
            Ok(()) => None,
            Err(error) => Some(self.end(
                EndReason::Budget(Budget::Output(error)),
                CloseClass::Internal,
            )),
        };
        self.end_batch();
        stop
    }

    fn append(&mut self, packet: &[u8]) -> Option<Stop> {
        self.buffers.translated.clear();
        match self.transform.frame(
            packet,
            &mut self.buffers.translated,
            &mut self.buffers.translation,
        ) {
            Ok(Translated::Unchanged) => self.encode(packet, CloseClass::Protocol),
            Ok(Translated::Written) => {
                let written = mem::take(&mut self.buffers.translated);
                let stop =
                    packets(&written).find_map(|packet| self.encode(packet, CloseClass::Internal));
                self.buffers.translated = written;
                stop
            }
            Err(fault) => Some(self.end(EndReason::Transform(fault), CloseClass::Internal)),
        }
    }

    fn encode(&mut self, packet: &[u8], class: CloseClass) -> Option<Stop> {
        match self.encoder.append_encoded(packet, self.compression) {
            Ok(()) => {
                self.observe(packet);
                None
            }
            Err(error) => Some(self.end(EndReason::Budget(Budget::Output(error)), class)),
        }
    }

    fn observe(&mut self, packet: &[u8]) {
        if let Some(closer) = &mut self.closer
            && let Some(id) = packet_id(packet)
        {
            closer.phase = closer.phase.after(id, closer.ids);
        }
    }

    fn end(&mut self, reason: EndReason, class: CloseClass) -> Stop {
        warn!("the writer ends the session: {reason}");
        self.disconnect(class);
        Stop::Ended(reason)
    }

    pub(crate) fn time_out(&mut self) -> Stop {
        let stop = self.end(EndReason::Timeout, CloseClass::Timeout);
        self.end_batch();
        stop
    }

    fn disconnect(&mut self, class: CloseClass) {
        let Some(closer) = &self.closer else {
            return;
        };
        let Some(state) = closer.phase.state() else {
            return;
        };
        let Some(native) = closer.bodies.body(state, class) else {
            return;
        };
        let body = self
            .transform
            .connection_packet(state, native, &mut self.buffers.translation);
        if let Err(error) = self.encoder.append_encoded(body, self.compression) {
            warn!("the disconnect could not be framed: {error:#}");
        }
    }
}

impl<T: FrameTransform> FrameWriter<T> {
    fn close_framed(&mut self) {
        let cipher = &mut self.cipher;
        let range = self.encoder.seal(|bytes| {
            if let Some(cipher) = cipher {
                cipher.encrypt(bytes);
            }
        });
        if !range.is_empty() {
            self.chunks.push_back(WireChunk::Framed(range));
        }
    }

    fn push_shared(&mut self, frame: Bytes) {
        if self.cipher.is_some() {
            self.encoder.append_framed(&frame);
        } else {
            self.close_framed();
            self.chunks.push_back(WireChunk::Shared(frame));
        }
    }
}

#[cfg(not(target_family = "wasm"))]
pub struct OutboundReceiver {
    batches: tokio::sync::mpsc::Receiver<OutboundBatch>,
    frames: FrameWriter,
    _end: tokio::sync::watch::Sender<Option<EndReason>>,
}

#[cfg(not(target_family = "wasm"))]
impl OutboundReceiver {
    pub(crate) fn new(
        batches: tokio::sync::mpsc::Receiver<OutboundBatch>,
        end: tokio::sync::watch::Sender<Option<EndReason>>,
    ) -> Self {
        Self {
            batches,
            frames: FrameWriter::new(
                PacketEncoder::new(),
                CompressionThreshold::default(),
                Identity,
            ),
            _end: end,
        }
    }

    pub fn try_recv(&mut self) -> Result<Bytes, tokio::sync::mpsc::error::TryRecvError> {
        loop {
            let batch = self.batches.try_recv()?;
            self.frames.frame(batch);
            let wire: Vec<u8> = self.frames.chunks().flatten().copied().collect();
            self.frames.clear();
            if !wire.is_empty() {
                return Ok(wire.into());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use mcrs_minecraft_cipher::StreamDecryptor;
    use mcrs_minecraft_protocol::common::KeepAlive;
    use mcrs_minecraft_protocol::game::ClientboundKeepAlive;

    use mcrs_minecraft_protocol::frame::PacketFrame;
    use mcrs_test_alloc::{CountingAllocator, allocations};

    use super::*;

    #[global_allocator]
    static GLOBAL: CountingAllocator = CountingAllocator;

    #[derive(Clone)]
    struct Twice;

    impl Twice {
        fn double(packet: &[u8], records: &mut BytesMut) -> Result<Translated, TransformFault> {
            for _ in 0..2 {
                records.extend_from_slice(&u32::try_from(packet.len()).unwrap().to_be_bytes());
                records.extend_from_slice(packet);
            }
            Ok(Translated::Written)
        }
    }

    impl FrameTransform for Twice {
        type Buffers = ();

        fn capacity((): &()) -> usize {
            0
        }

        fn inbound(
            &mut self,
            _frame: &PacketFrame,
            _out: &mut Vec<PacketFrame>,
            (): &mut (),
        ) -> Result<Translated, TransformFault> {
            Ok(Translated::Unchanged)
        }

        fn outbound(
            &mut self,
            packet: &[u8],
            records: &mut BytesMut,
            (): &mut (),
        ) -> Result<Translated, TransformFault> {
            Self::double(packet, records)
        }

        fn frame(
            &mut self,
            packet: &[u8],
            records: &mut BytesMut,
            (): &mut (),
        ) -> Result<Translated, TransformFault> {
            Self::double(packet, records)
        }

        fn connection_packet<'a>(
            &'a mut self,
            _state: ConnectionState,
            native: &'a [u8],
            (): &'a mut (),
        ) -> &'a [u8] {
            native
        }
    }

    fn keep_alive(payload: i64) -> ClientboundKeepAlive {
        ClientboundKeepAlive(KeepAlive { payload })
    }

    fn entity_records(first: i64, count: i64) -> Bytes {
        let mut records = BytesMut::new();
        for payload in first..first + count {
            write_record(&mut records, &keep_alive(payload)).unwrap();
        }
        records.freeze()
    }

    fn ordered_record(payload: i64) -> Bytes {
        let mut record = BytesMut::new();
        write_record(&mut record, &keep_alive(payload)).unwrap();
        record.freeze()
    }

    fn contents(batch: &OutboundBatch) -> Vec<Bytes> {
        batch
            .parts
            .iter()
            .filter_map(|part| match part {
                OutboundPart::Packets(bytes) => Some(bytes.clone()),
                _ => None,
            })
            .collect()
    }

    fn configuration_close() -> mcrs_minecraft_protocol::configuration::ClientboundDisconnect {
        mcrs_minecraft_protocol::configuration::ClientboundDisconnect {
            reason: mcrs_minecraft_text::Text::from("closed"),
        }
    }

    fn closed_after_login_finished(acknowledged: bool) -> Vec<u8> {
        let bodies = DisconnectBodies::default()
            .with(CloseClass::Protocol, &configuration_close())
            .unwrap();
        let mut queue = WriterQueue::<Identity>::default();
        queue.append_shared(Bytes::from(login_finished()));
        if acknowledged {
            queue.login_acknowledged();
        }
        queue.end(CloseClass::Protocol);

        let mut writer = FrameWriter::new(PacketEncoder::new(), CompressionThreshold(-1), Identity)
            .with_disconnect(Some(bodies), EndpointProfile::NATIVE);
        while let Some(batch) = queue.pop() {
            writer.frame(batch);
        }
        writer.chunks().flatten().copied().collect()
    }

    fn login_finished() -> Vec<u8> {
        vec![u8::try_from(login::ClientboundLoginFinished::ID).unwrap()]
    }

    #[test]
    fn a_close_after_the_login_acknowledgement_sends_the_configuration_text() {
        let mut expected = PacketEncoder::new();
        expected
            .append_encoded(&login_finished(), CompressionThreshold(-1))
            .unwrap();
        let login_frame = expected.take();
        expected
            .append_packet(&configuration_close(), CompressionThreshold(-1))
            .unwrap();
        let close_frame = expected.take();
        assert_eq!(closed_after_login_finished(false), &login_frame[..]);
        assert_eq!(
            closed_after_login_finished(true),
            [&login_frame[..], &close_frame[..]].concat()
        );
    }

    #[test]
    fn a_cipher_switch_encrypts_from_the_next_frame_and_no_earlier() {
        let key = StreamKey::new([7; 16], [9; 16]);
        let mut queue = WriterQueue::<Identity>::default();
        queue
            .append(&keep_alive(1), &mut FrameBuffers::default())
            .unwrap();
        queue.switch_cipher(key.clone());
        queue
            .append(&keep_alive(2), &mut FrameBuffers::default())
            .unwrap();
        queue.append_framed(
            Bytes::from_static(&[3, 0xAA, 0xBB, 0xCC]),
            Bytes::from_static(&[0xAA, 0xBB, 0xCC]),
        );
        queue.close();

        let mut writer = FrameWriter::new(PacketEncoder::new(), CompressionThreshold(-1), Identity);
        while let Some(batch) = queue.pop() {
            writer.frame(batch);
        }
        let wire: Vec<u8> = writer.chunks().flatten().copied().collect();

        let mut plain = PacketEncoder::new();
        plain
            .append_packet(&keep_alive(1), CompressionThreshold(-1))
            .unwrap();
        let first = plain.take();
        plain
            .append_packet(&keep_alive(2), CompressionThreshold(-1))
            .unwrap();
        let mut sealed = plain.take();
        sealed.extend_from_slice(&[3, 0xAA, 0xBB, 0xCC]);

        let (head, tail) = wire.split_at(first.len());
        let mut opened = tail.to_vec();
        StreamDecryptor::new(&key).decrypt(&mut opened);
        assert_eq!(head, &first[..]);
        assert_eq!(opened, sealed);
    }

    #[test]
    fn a_packet_written_after_deferred_entity_bytes_reaches_the_writer_first() {
        let mut queue = WriterQueue::<Identity>::default();
        let entities = entity_records(0, 1000);
        queue
            .append_deferred(entities.clone(), &mut FrameBuffers::default())
            .unwrap();
        queue
            .append(&keep_alive(-1), &mut FrameBuffers::default())
            .unwrap();
        queue.close();

        assert_eq!(contents(&queue.pop().unwrap()), vec![ordered_record(-1)]);
        assert_eq!(contents(&queue.pop().unwrap()), vec![entities]);
        assert!(queue.pop().is_none());
    }

    #[test]
    fn deferred_bytes_reach_the_writer_in_small_batches() {
        let mut queue = WriterQueue::<Identity>::default();
        let records = entity_records(0, 2000);
        for _ in 0..64 {
            queue
                .append_deferred(records.clone(), &mut FrameBuffers::default())
                .unwrap();
        }
        let first = queue.pop().unwrap();
        assert!(
            first.bytes() <= DEFERRED_BATCH_BYTES.max(records.len()),
            "a column written next waits behind at most one small batch"
        );
    }

    #[test]
    fn a_fence_keeps_the_deferred_bytes_before_the_next_packet() {
        let mut queue = WriterQueue::<Identity>::default();
        let entities = entity_records(0, 10);
        queue
            .append_deferred(entities.clone(), &mut FrameBuffers::default())
            .unwrap();
        queue.fence();
        queue
            .append(&keep_alive(-1), &mut FrameBuffers::default())
            .unwrap();
        queue.close();

        assert_eq!(
            contents(&queue.pop().unwrap()),
            vec![entities, ordered_record(-1)]
        );
        assert!(queue.pop().is_none());
    }

    #[test]
    fn a_translating_transform_rewrites_each_packet_at_both_stages() {
        let mut queue = WriterQueue::new(CompressionThreshold(-1), Twice);
        assert!(
            queue
                .append(&keep_alive(1), &mut FrameBuffers::default())
                .is_ok()
        );
        assert_eq!(
            queue
                .append_records(entity_records(2, 2), &mut FrameBuffers::default())
                .unwrap(),
            4
        );
        assert_eq!(
            queue
                .append_deferred(entity_records(4, 1), &mut FrameBuffers::default())
                .unwrap(),
            2
        );
        assert_eq!(
            queue.append_translation(
                ordered_record(5).get(RECORD_LENGTH_BYTES..).unwrap(),
                &mut FrameBuffers::default()
            ),
            Ok(Translated::Written)
        );
        queue.close();

        let mut writer = FrameWriter::new(PacketEncoder::new(), CompressionThreshold(-1), Twice);
        while let Some(batch) = queue.pop() {
            assert_eq!(writer.frame(batch), None);
        }
        let wire: Vec<u8> = writer.chunks().flatten().copied().collect();

        let mut expected = PacketEncoder::new();
        for payload in [1, 2, 3, 5, 4] {
            for _ in 0..4 {
                expected
                    .append_packet(&keep_alive(payload), CompressionThreshold(-1))
                    .unwrap();
            }
        }
        assert_eq!(wire, &expected.take()[..]);
    }

    #[test]
    fn the_identity_seams_allocate_nothing() {
        let mut queue = WriterQueue::<Identity>::default();
        let mut writer = FrameWriter::new(PacketEncoder::new(), CompressionThreshold(-1), Identity);
        let records = entity_records(1, 3);
        let record = ordered_record(9);
        let packet = record.get(RECORD_LENGTH_BYTES..).unwrap();
        assert!(
            queue
                .append(&keep_alive(0), &mut FrameBuffers::default())
                .is_ok()
        );
        for _ in 0..4 {
            assert_eq!(writer.append(packet), None);
        }
        writer.close_framed();
        writer.clear();
        let mut buffers = FrameBuffers::default();

        let before = allocations();
        let translated = queue.translate(records.clone(), &mut buffers).unwrap();
        let shared = queue.append_translation(packet, &mut buffers).unwrap();
        let framed = writer.append(packet);
        assert_eq!(allocations() - before, 0);
        assert_eq!(translated.as_ptr(), records.as_ptr());
        assert_eq!(shared, Translated::Unchanged);
        assert_eq!(framed, None);
    }

    #[test]
    fn a_small_batch_reuses_its_block_and_a_large_batch_takes_an_exact_one() {
        let mut queue = WriterQueue::new(CompressionThreshold(-1), Twice);
        let mut buffers = FrameBuffers::default();
        let mut batch_of = |queue: &mut WriterQueue<Twice>, len: usize| {
            queue
                .append_translation(&vec![1; len], &mut buffers)
                .unwrap();
            queue.close();
            let Some(OutboundPart::Packets(records)) = queue.pop().unwrap().parts.pop() else {
                panic!("translated records are packets");
            };
            records
        };

        let block = batch_of(&mut queue, 100).as_ptr();
        for _ in 0..3 {
            assert_eq!(batch_of(&mut queue, 100).as_ptr(), block);
        }

        let large = batch_of(&mut queue, SHARED_BLOCK_BATCH_BYTES + 1);
        assert_eq!(queue.records.capacity(), 0);
        let large = large.try_into_mut().unwrap();
        assert_eq!(large.capacity(), large.len());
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

    fn capacity_after_an_idle_writer<T: FrameTransform>(
        transform: T,
        compression: CompressionThreshold,
        body: &[u8],
    ) -> (usize, usize) {
        let mut queue = WriterQueue::<Identity>::default();
        queue.append_shared(Bytes::copy_from_slice(body));
        queue.close();
        let mut writer = FrameWriter::new(PacketEncoder::new(), compression, transform);
        assert_eq!(writer.frame(queue.pop().unwrap()), None);
        writer.clear();
        let busy = writer.capacity();
        writer.release_large_buffers();
        (busy, writer.capacity())
    }

    #[test]
    fn an_idle_writer_keeps_small_buffers_and_gives_up_large_ones() {
        let off = CompressionThreshold(-1);
        let small = vec![1; 1024];
        let large = vec![1; KEPT_WHILE_IDLE + 1];
        let mut noise = 1u32;
        let incompressible: Vec<u8> = large
            .iter()
            .map(|_| {
                noise = noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                noise.to_be_bytes()[0]
            })
            .collect();
        let rows = [
            (
                "small",
                capacity_after_an_idle_writer(Identity, off, &small),
            ),
            (
                "small translated",
                capacity_after_an_idle_writer(Twice, off, &small),
            ),
            (
                "large",
                capacity_after_an_idle_writer(Identity, off, &large),
            ),
            (
                "large compressed",
                capacity_after_an_idle_writer(Identity, CompressionThreshold(256), &incompressible),
            ),
            (
                "large translated",
                capacity_after_an_idle_writer(Twice, off, &large),
            ),
        ];
        for (name, (busy, idle)) in rows {
            assert!(busy > 0, "{name}");
            let kept = if busy > KEPT_WHILE_IDLE { 0 } else { busy };
            assert_eq!(idle, kept, "{name}");
            assert_eq!(busy > KEPT_WHILE_IDLE, name.starts_with("large"), "{name}");
        }
    }
}
