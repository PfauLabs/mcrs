use std::collections::VecDeque;
use std::{iter, mem};

use bytes::{Bytes, BytesMut};
use mcrs_minecraft_cipher::{StreamEncryptor, StreamKey};
use mcrs_minecraft_protocol::frame::{
    Budget, CloseClass, FrameTransform, Identity, TransformFault, Translated,
};
use mcrs_minecraft_protocol::{
    CompressionThreshold, ConnectionState, Decode, Encode, EndpointProfile, Packet, PacketEncoder,
    RECORD_LENGTH_BYTES, SwitchMode, VarInt, login, login_26_3, write_record,
};
use tracing::warn;

use crate::session_end::{DisconnectBodies, EndReason, WriterReport};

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
const KEPT_CAPACITY: usize = 64 * 1024;

fn take_bytes(buf: &mut BytesMut) -> Bytes {
    if buf.capacity() > KEPT_CAPACITY {
        mem::take(buf).freeze()
    } else {
        buf.split().freeze()
    }
}

fn clear_scratch(buf: &mut BytesMut) {
    if buf.capacity() > KEPT_CAPACITY {
        *buf = BytesMut::new();
    } else {
        buf.clear();
    }
}

#[derive(Debug)]
pub(crate) enum AppendError {
    Encode(mcrs_minecraft_protocol::Error),
    Transform(TransformFault),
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
    scratch: BytesMut,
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
            scratch: BytesMut::new(),
        }
    }

    pub(crate) fn compression(&self) -> CompressionThreshold {
        self.compression
    }

    pub(crate) fn append<P: Packet + Encode>(&mut self, packet: &P) -> Result<(), AppendError> {
        let start = self.records.len();
        write_record(&mut self.records, packet).map_err(AppendError::Encode)?;
        self.scratch.clear();
        let encoded = self
            .records
            .get(start + RECORD_LENGTH_BYTES..)
            .unwrap_or_default();
        let outcome = self.transform.outbound(encoded, &mut self.scratch);
        match outcome {
            Ok(Translated::Unchanged) => {
                clear_scratch(&mut self.scratch);
            }
            Ok(Translated::Written) => {
                self.records.truncate(start);
                self.records.extend_from_slice(&self.scratch);
                clear_scratch(&mut self.scratch);
            }
            Err(fault) => {
                clear_scratch(&mut self.scratch);
                self.records.truncate(start);
                return Err(AppendError::Transform(fault));
            }
        }
        if self.records.len() >= MAX_QUEUED_BYTES_PER_SOCKET {
            self.close_records();
        }
        Ok(())
    }

    pub(crate) fn translate_shared(
        &mut self,
        packet: &[u8],
    ) -> Result<Option<Bytes>, TransformFault> {
        clear_scratch(&mut self.scratch);
        match self.transform.outbound(packet, &mut self.scratch) {
            Ok(Translated::Unchanged) => {
                clear_scratch(&mut self.scratch);
                Ok(None)
            }
            Ok(Translated::Written) => Ok(Some(take_bytes(&mut self.scratch))),
            Err(fault) => {
                clear_scratch(&mut self.scratch);
                Err(fault)
            }
        }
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

    pub(crate) fn append_records(&mut self, records: Bytes) -> Result<usize, TransformFault> {
        let records = self.translate(records)?;
        Ok(self.append_translated(records))
    }

    pub(crate) fn append_translated(&mut self, records: Bytes) -> usize {
        if records.is_empty() {
            return 0;
        }
        let count = packets(&records).count();
        self.close_records();
        self.push(OutboundPart::Packets(records));
        count
    }

    pub(crate) fn append_framed(&mut self, frame: Bytes, packet: Bytes) {
        self.close_records();
        self.push(OutboundPart::Framed { frame, packet });
    }

    pub(crate) fn append_deferred(&mut self, records: Bytes) -> Result<usize, TransformFault> {
        let records = self.translate(records)?;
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

    fn translate(&mut self, records: Bytes) -> Result<Bytes, TransformFault> {
        let mut rebuilt: Option<BytesMut> = None;
        let mut offset = 0;
        for record in record_slices(&records) {
            self.scratch.clear();
            let encoded = record.get(RECORD_LENGTH_BYTES..).unwrap_or_default();
            match self.transform.outbound(encoded, &mut self.scratch) {
                Ok(Translated::Unchanged) => {
                    if let Some(rebuilt) = &mut rebuilt {
                        rebuilt.extend_from_slice(record);
                    }
                }
                Ok(Translated::Written) => rebuilt
                    .get_or_insert_with(|| {
                        BytesMut::from(records.get(..offset).unwrap_or_default())
                    })
                    .extend_from_slice(&self.scratch),
                Err(fault) => {
                    clear_scratch(&mut self.scratch);
                    return Err(fault);
                }
            }
            offset = offset.saturating_add(record.len());
        }
        clear_scratch(&mut self.scratch);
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
        (!batch.parts.is_empty()).then_some(batch)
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
            let records = take_bytes(&mut self.records);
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
            (Self::Configuration, _) if id == ids.finish_configuration => Self::Game,
            (Self::Game, _) if id == ids.start_configuration => Self::Configuration,
            (phase, _) => phase,
        }
    }

    pub(crate) fn state(self) -> Option<ConnectionState> {
        match self {
            Self::Login => Some(ConnectionState::Login),
            Self::Acknowledgement => None,
            Self::Configuration => Some(ConnectionState::Configuration),
            Self::Game => Some(ConnectionState::Game),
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

pub(crate) struct FrameWriter<T = Identity> {
    encoder: PacketEncoder,
    compression: CompressionThreshold,
    cipher: Option<StreamEncryptor>,
    transform: T,
    scratch: BytesMut,
    closer: Option<Closer>,
    report: WriterReport,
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
            scratch: BytesMut::new(),
            closer: None,
            report: WriterReport::default(),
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

    pub(crate) fn report(&self, held: usize) -> WriterReport {
        WriterReport {
            held,
            ..self.report
        }
    }

    pub(crate) fn frame_into(
        &mut self,
        batch: OutboundBatch,
        chunks: &mut Vec<Bytes>,
    ) -> Option<Stop> {
        for part in batch.parts {
            let stop = match part {
                OutboundPart::Packets(records) => {
                    packets(&records).find_map(|packet| self.append(packet))
                }
                OutboundPart::Shared(packet) => self.append(&packet),
                OutboundPart::Framed { frame, packet } => {
                    self.take_into(chunks);
                    self.push_chunk(frame, chunks);
                    self.report.unchanged = self.report.unchanged.saturating_add(1);
                    self.observe(&packet);
                    None
                }
                OutboundPart::Compression(threshold) => {
                    self.compression = threshold;
                    None
                }
                OutboundPart::Cipher(key) => {
                    self.take_into(chunks);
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
                self.take_into(chunks);
                return stop;
            }
        }
        self.take_into(chunks);
        None
    }

    fn append(&mut self, packet: &[u8]) -> Option<Stop> {
        self.scratch.clear();
        match self.transform.frame(packet, &mut self.scratch) {
            Ok(Translated::Unchanged) => {
                clear_scratch(&mut self.scratch);
                self.report.unchanged = self.report.unchanged.saturating_add(1);
                self.encode(packet, CloseClass::Protocol)
            }
            Ok(Translated::Written) => {
                self.report.translated = self.report.translated.saturating_add(1);
                let written = mem::take(&mut self.scratch);
                let stop =
                    packets(&written).find_map(|packet| self.encode(packet, CloseClass::Internal));
                if written.capacity() <= KEPT_CAPACITY {
                    self.scratch = written;
                }
                stop
            }
            Err(fault) => {
                clear_scratch(&mut self.scratch);
                Some(self.end(EndReason::Transform(fault), CloseClass::Internal))
            }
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
        let Some(id) = packet_id(packet) else {
            return;
        };
        self.report.last_out = Some(id);
        if let Some(closer) = &mut self.closer {
            closer.phase = closer.phase.after(id, closer.ids);
        }
    }

    fn end(&mut self, reason: EndReason, class: CloseClass) -> Stop {
        warn!("the writer ends the session: {reason}");
        self.disconnect(class);
        Stop::Ended(reason)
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
        let body = self.transform.disconnect(state, class, native);
        if let Err(error) = self.encoder.append_encoded(body, self.compression) {
            warn!("the disconnect could not be framed: {error:#}");
        }
    }
}

impl<T> FrameWriter<T> {
    fn take_into(&mut self, chunks: &mut Vec<Bytes>) {
        let framed = self.encoder.take();
        if framed.is_empty() {
            return;
        }
        let Some(cipher) = &mut self.cipher else {
            chunks.push(framed.freeze());
            return;
        };
        let mut sealed = framed;
        cipher.encrypt(&mut sealed);
        chunks.push(sealed.freeze());
    }

    fn push_chunk(&mut self, chunk: Bytes, chunks: &mut Vec<Bytes>) {
        let Some(cipher) = &mut self.cipher else {
            chunks.push(chunk);
            return;
        };
        let mut sealed = BytesMut::from(&chunk[..]);
        cipher.encrypt(&mut sealed);
        chunks.push(sealed.freeze());
    }
}

#[cfg(not(target_family = "wasm"))]
pub struct OutboundReceiver {
    batches: tokio::sync::mpsc::Receiver<OutboundBatch>,
    frames: FrameWriter,
    chunks: Vec<Bytes>,
    _report: tokio::sync::watch::Sender<WriterReport>,
}

#[cfg(not(target_family = "wasm"))]
impl OutboundReceiver {
    pub(crate) fn new(
        batches: tokio::sync::mpsc::Receiver<OutboundBatch>,
        report: tokio::sync::watch::Sender<WriterReport>,
    ) -> Self {
        Self {
            batches,
            frames: FrameWriter::new(
                PacketEncoder::new(),
                CompressionThreshold::default(),
                Identity,
            ),
            chunks: Vec::new(),
            _report: report,
        }
    }

    pub fn try_recv(&mut self) -> Result<Bytes, tokio::sync::mpsc::error::TryRecvError> {
        loop {
            let batch = self.batches.try_recv()?;
            self.frames.frame_into(batch, &mut self.chunks);
            if !self.chunks.is_empty() {
                return Ok(self.chunks.drain(..).flatten().collect());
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
        fn inbound(
            &mut self,
            _frame: &PacketFrame,
            _out: &mut Vec<PacketFrame>,
        ) -> Result<Translated, TransformFault> {
            Ok(Translated::Unchanged)
        }

        fn outbound(
            &mut self,
            packet: &[u8],
            records: &mut BytesMut,
        ) -> Result<Translated, TransformFault> {
            Self::double(packet, records)
        }

        fn frame(
            &mut self,
            packet: &[u8],
            records: &mut BytesMut,
        ) -> Result<Translated, TransformFault> {
            Self::double(packet, records)
        }

        fn disconnect<'a>(
            &'a mut self,
            _state: ConnectionState,
            _class: CloseClass,
            native: &'a [u8],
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
        let mut chunks = Vec::new();
        while let Some(batch) = queue.pop() {
            writer.frame_into(batch, &mut chunks);
        }
        chunks.iter().flatten().copied().collect()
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
        queue.append(&keep_alive(1)).unwrap();
        queue.switch_cipher(key.clone());
        queue.append(&keep_alive(2)).unwrap();
        queue.append_framed(
            Bytes::from_static(&[3, 0xAA, 0xBB, 0xCC]),
            Bytes::from_static(&[0xAA, 0xBB, 0xCC]),
        );
        queue.close();

        let mut writer = FrameWriter::new(PacketEncoder::new(), CompressionThreshold(-1), Identity);
        let mut chunks = Vec::new();
        while let Some(batch) = queue.pop() {
            writer.frame_into(batch, &mut chunks);
        }
        let wire: Vec<u8> = chunks.iter().flatten().copied().collect();

        let mut plain = PacketEncoder::new();
        plain
            .append_packet(&keep_alive(1), CompressionThreshold(-1))
            .unwrap();
        let first = plain.take();
        plain
            .append_packet(&keep_alive(2), CompressionThreshold(-1))
            .unwrap();
        let mut sealed = plain.take().to_vec();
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
        queue.append_deferred(entities.clone()).unwrap();
        queue.append(&keep_alive(-1)).unwrap();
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
            queue.append_deferred(records.clone()).unwrap();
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
        queue.append_deferred(entities.clone()).unwrap();
        queue.fence();
        queue.append(&keep_alive(-1)).unwrap();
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
        assert!(queue.append(&keep_alive(1)).is_ok());
        assert_eq!(queue.append_records(entity_records(2, 2)).unwrap(), 4);
        assert_eq!(queue.append_deferred(entity_records(4, 1)).unwrap(), 2);
        let shared = queue
            .translate_shared(ordered_record(5).get(RECORD_LENGTH_BYTES..).unwrap())
            .unwrap()
            .unwrap();
        assert_eq!(queue.append_translated(shared), 2);
        queue.close();

        let mut writer = FrameWriter::new(PacketEncoder::new(), CompressionThreshold(-1), Twice);
        let mut chunks = Vec::new();
        while let Some(batch) = queue.pop() {
            assert_eq!(writer.frame_into(batch, &mut chunks), None);
        }
        let wire: Vec<u8> = chunks.iter().flatten().copied().collect();

        let mut expected = PacketEncoder::new();
        for payload in [1, 2, 3, 5, 4] {
            for _ in 0..4 {
                expected
                    .append_packet(&keep_alive(payload), CompressionThreshold(-1))
                    .unwrap();
            }
        }
        assert_eq!(wire, &expected.take()[..]);
        let report = writer.report(0);
        assert_eq!((report.unchanged, report.translated), (0, 10));
    }

    #[test]
    fn the_identity_seams_allocate_nothing() {
        let mut queue = WriterQueue::<Identity>::default();
        let mut writer = FrameWriter::new(PacketEncoder::new(), CompressionThreshold(-1), Identity);
        let records = entity_records(1, 3);
        let record = ordered_record(9);
        let packet = record.get(RECORD_LENGTH_BYTES..).unwrap();
        assert!(queue.append(&keep_alive(0)).is_ok());
        for _ in 0..4 {
            assert_eq!(writer.append(packet), None);
        }
        writer.take_into(&mut Vec::with_capacity(1));

        let before = allocations();
        let translated = queue.translate(records.clone()).unwrap();
        let shared = queue.translate_shared(packet).unwrap();
        let framed = writer.append(packet);
        assert_eq!(allocations() - before, 0);
        assert_eq!(translated.as_ptr(), records.as_ptr());
        assert_eq!(shared, None);
        assert_eq!(framed, None);
    }

    #[test]
    fn large_record_batch_gives_up_its_buffer() {
        let mut queue = WriterQueue::<Identity>::default();
        for payload in 0..8_000 {
            queue.append(&keep_alive(payload)).unwrap();
        }
        queue.close();
        drop(queue.pop());

        queue.append(&keep_alive(0)).unwrap();
        assert!(queue.records.capacity() <= KEPT_CAPACITY);
    }

    #[test]
    fn small_record_batches_reuse_the_buffer() {
        let mut queue = WriterQueue::<Identity>::default();
        let mut pointers = Vec::new();
        for _ in 0..3 {
            queue.append(&keep_alive(1)).unwrap();
            queue.close();
            let batch = queue.pop().unwrap();
            assert!(queue.records.capacity() > 0);
            pointers.push(contents(&batch)[0].as_ptr());
        }
        assert_eq!(pointers[1], pointers[2]);
    }

    #[test]
    fn large_translated_packets_do_not_stay_in_scratch_buffers() {
        let mut queue = WriterQueue::new(CompressionThreshold(-1), Twice);
        let large = vec![0x2A_u8; KEPT_CAPACITY / 2 + 64];
        let shared = queue.translate_shared(&large).unwrap().unwrap();
        drop(shared);
        assert!(queue.scratch.capacity() <= KEPT_CAPACITY);

        let mut large_record = BytesMut::new();
        large_record.extend_from_slice(&u32::try_from(large.len()).unwrap().to_be_bytes());
        large_record.extend_from_slice(&large);
        let _ = queue.append_records(large_record.freeze()).unwrap();
        assert!(queue.scratch.capacity() <= KEPT_CAPACITY);

        queue.close();
        let mut writer = FrameWriter::new(PacketEncoder::new(), CompressionThreshold(-1), Twice);
        let mut chunks = Vec::new();
        while let Some(batch) = queue.pop() {
            assert_eq!(writer.frame_into(batch, &mut chunks), None);
        }
        assert!(writer.scratch.capacity() <= KEPT_CAPACITY);
    }
}
