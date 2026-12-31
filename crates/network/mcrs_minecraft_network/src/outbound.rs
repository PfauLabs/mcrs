use std::collections::VecDeque;
use std::{io, mem};

use bytes::{Bytes, BytesMut};
use mcrs_minecraft_cipher::{StreamEncryptor, StreamKey};
use mcrs_minecraft_protocol::common::KeepAlive;
use mcrs_minecraft_protocol::frame::{
    Budget, CloseClass, DeflatedBody, FaultKind, FrameError, FrameTransform, Identity, PacketHead,
    PreparedPart, Subjects, TransformFault, Translated,
};
use mcrs_minecraft_protocol::{
    CompressionThreshold, ConnectionState, Encode, EndpointProfile, Packet, PacketEncoder,
    PacketError, RECORD_LENGTH_BYTES, SwitchMode, configuration, game, login, login_26_3,
    record_packets, translate_records, write_headed_record, write_raw_record, write_record,
};
use tokio::io::AsyncWrite;
use tokio::sync::oneshot;
use tracing::warn;

use crate::Instant;
use crate::frame_output::{FrameChunks, FrameHook, FrameIds, Hooked, packet_id};
use crate::session_end::{DisconnectBodies, EndReason};
use crate::shared_frames::{
    FoundFrame, FoundRecords, NoFrame, Packets, SharedBlocks, SharedRecords, SharedShape, common_id,
};
#[cfg(not(target_family = "wasm"))]
use crate::traffic::EndReport;
use crate::traffic::PoolTime;

pub const MAX_QUEUED_BYTES_PER_SOCKET: usize = 4 * 1024 * 1024;

#[derive(Debug)]
enum OutboundPart {
    Packets(Bytes),
    Shared(Bytes),
    Framed {
        frames: Bytes,
        ids: FrameIds,
        count: u32,
    },
    Headed(PacketHead, DeflatedBody),
    Fact(Bytes),
    Compression(CompressionThreshold),
    Cipher(StreamKey),
    LoginAcknowledged,
    End(CloseClass),
}

impl OutboundPart {
    fn len(&self) -> usize {
        match self {
            Self::Packets(bytes)
            | Self::Shared(bytes)
            | Self::Fact(bytes)
            | Self::Framed { frames: bytes, .. } => bytes.len(),
            Self::Headed(head, body) => head.bytes().len().saturating_add(body.compressed_len()),
            Self::Compression(_) | Self::Cipher(_) | Self::LoginAcknowledged | Self::End(_) => 0,
        }
    }
}

#[derive(Debug)]
pub(crate) enum Handed {
    Batch(OutboundBatch),
    Closed,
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

const PARTS_KEPT_WHILE_IDLE: usize = 4;

#[derive(Debug)]
pub(crate) enum AppendError {
    Encode(PacketError),
    Transform(TransformFault),
}

impl From<TransformFault> for AppendError {
    fn from(fault: TransformFault) -> Self {
        Self::Transform(fault)
    }
}

pub struct FrameBuffers<T: FrameTransform> {
    translated: BytesMut,
    translation: Translation<T>,
}

struct Translation<T: FrameTransform> {
    buffers: T::Buffers,
    longest: usize,
}

impl<T: FrameTransform> Default for FrameBuffers<T> {
    fn default() -> Self {
        Self {
            translated: BytesMut::new(),
            translation: Translation {
                buffers: T::Buffers::default(),
                longest: 0,
            },
        }
    }
}

impl<T: FrameTransform> Translation<T> {
    fn outbound(
        &mut self,
        transform: &mut T,
        packet: &[u8],
        subjects: Subjects,
        out: &mut BytesMut,
    ) -> Result<Translated, TransformFault> {
        let start = out.len();
        let written = transform.outbound(packet, subjects, out, &mut self.buffers);
        let output = out.len().saturating_sub(start);
        self.longest = self.longest.max(packet.len()).max(output);
        written
    }
}

impl<T: FrameTransform> FrameBuffers<T> {
    pub fn release_spare(&mut self, kept: impl Fn(usize, usize) -> usize) {
        let longest = mem::take(&mut self.translation.longest);
        let capacity = self.translated.capacity();
        let room = kept(longest, capacity);
        if room < capacity {
            self.translated = BytesMut::with_capacity(room);
        }
        T::release_spare(&mut self.translation.buffers, |capacity| {
            kept(longest, capacity)
        });
    }

    pub(crate) fn translate_packet<'a>(
        &'a mut self,
        transform: &mut T,
        packet: &'a [u8],
        subjects: Subjects,
    ) -> Result<(Translated, &'a [u8]), TransformFault> {
        let Self {
            translated,
            translation,
        } = self;
        translated.clear();
        let written = translation.outbound(transform, packet, subjects, translated)?;
        Ok(match written {
            Translated::Unchanged => (Translated::Unchanged, packet),
            Translated::Written => (Translated::Written, translated),
        })
    }

    pub(crate) fn translate_records(
        &mut self,
        transform: &mut T,
        records: Bytes,
        subjects: Subjects,
    ) -> Result<Bytes, TransformFault> {
        let Self {
            translated,
            translation,
        } = self;
        translate_records(records, translated, |packet, out| {
            translation.outbound(transform, packet, subjects, out)
        })
    }

    pub(crate) fn translate_onto(
        &mut self,
        transform: &mut T,
        packet: &[u8],
        subjects: Subjects,
        out: &mut BytesMut,
    ) -> Result<(), AppendError> {
        let start = out.len();
        let written = match self.translation.outbound(transform, packet, subjects, out) {
            Ok(Translated::Unchanged) => {
                write_raw_record(out, packet).map_err(|error| AppendError::Encode(error.into()))
            }
            Ok(Translated::Written) => Ok(()),
            Err(fault) => Err(AppendError::Transform(fault)),
        };
        if written.is_err() {
            out.truncate(start);
        }
        written
    }

    pub(crate) fn translate_form(
        &mut self,
        transform: &mut T,
        unpacked: &[u8],
        source: &Bytes,
        shape: SharedShape,
    ) -> Result<SharedRecords<T::Tally>, NoFrame> {
        let before = transform.tally();
        let records = self.form_records(transform, unpacked, source, shape);
        let change = transform.tally_since(&before);
        transform.set_tally(&before);
        records.map(|records| SharedRecords { records, change })
    }

    fn form_records(
        &mut self,
        transform: &mut T,
        unpacked: &[u8],
        source: &Bytes,
        shape: SharedShape,
    ) -> Result<Bytes, NoFrame> {
        if let SharedShape::Run(subjects) = shape {
            if subjects == Subjects::Any {
                common_id(Packets::Records(source).iter()).ok_or(NoFrame::Refused)?;
            }
            let records = self.translate_records(transform, source.clone(), subjects);
            return records.map_err(|_| NoFrame::Refused);
        }
        let is_packed = matches!(shape, SharedShape::Packed { .. });
        let mut record =
            BytesMut::with_capacity(RECORD_LENGTH_BYTES.saturating_add(unpacked.len()));
        self.translate_onto(transform, unpacked, Subjects::Any, &mut record)
            .map_err(|error| match error {
                AppendError::Transform(fault) if is_packed => {
                    NoFrame::Failed(EndReason::Transform(fault))
                }
                AppendError::Transform(_) | AppendError::Encode(_) => NoFrame::Refused,
            })?;
        only_record(&record).ok_or(NoFrame::Refused)?;
        Ok(record.freeze())
    }

    pub fn translate_row(
        &mut self,
        transform: &mut T,
        row: &[u8],
        subjects: Subjects,
        out: &mut BytesMut,
    ) -> Result<(), TransformFault> {
        let start = out.len();
        for packet in record_packets(row) {
            let written = packet.map_err(TransformFault::from).and_then(|packet| {
                let written = self.translate_onto(transform, packet, subjects, out);
                written.map_err(|error| match error {
                    AppendError::Transform(fault) => fault,
                    AppendError::Encode(_) => TransformFault {
                        id: packet_id(packet).unwrap_or(-1),
                        kind: FaultKind::Internal,
                    },
                })
            });
            if written.is_err() {
                out.truncate(start);
                return written;
            }
        }
        Ok(())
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
        let start = self.records.len();
        write_record(&mut self.records, packet).map_err(AppendError::Encode)?;
        self.translate_from(start, buffers)?;
        self.end_packet();
        Ok(())
    }

    pub(crate) fn write_headed(
        &mut self,
        head: &PacketHead,
        body: &[u8],
        buffers: &mut FrameBuffers<T>,
    ) -> Result<(), AppendError> {
        let start = self.records.len();
        write_headed_record(&mut self.records, head, body)
            .map_err(|error| AppendError::Encode(error.into()))?;
        self.translate_from(start, buffers)?;
        self.end_packet();
        Ok(())
    }

    pub(crate) fn append_shared_body(&mut self, head: PacketHead, body: DeflatedBody) {
        self.close_records();
        self.push(OutboundPart::Headed(head, body));
    }

    fn translate_from(
        &mut self,
        start: usize,
        buffers: &mut FrameBuffers<T>,
    ) -> Result<(), AppendError> {
        let FrameBuffers {
            translated,
            translation,
        } = buffers;
        translated.clear();
        let encoded = self
            .records
            .get(start + RECORD_LENGTH_BYTES..)
            .unwrap_or_default();
        let written = translation.outbound(&mut self.transform, encoded, Subjects::Any, translated);
        match written {
            Ok(Translated::Unchanged) => Ok(()),
            Ok(Translated::Written) => {
                self.records.truncate(start);
                self.records.extend_from_slice(translated);
                Ok(())
            }
            Err(fault) => {
                self.records.truncate(start);
                Err(AppendError::Transform(fault))
            }
        }
    }

    pub(crate) fn bound_records(&mut self) {
        if self.records.len() >= MAX_QUEUED_BYTES_PER_SOCKET {
            self.close_records();
        }
    }

    pub(crate) fn translate_shared<'a>(
        &mut self,
        packet: &'a [u8],
        buffers: &'a mut FrameBuffers<T>,
    ) -> Result<(Translated, &'a [u8]), TransformFault> {
        buffers.translate_packet(&mut self.transform, packet, Subjects::Any)
    }

    pub(crate) fn append_unframed(
        &mut self,
        packet: &Bytes,
        buffers: &mut FrameBuffers<T>,
    ) -> Result<(), TransformFault> {
        match self.translate_shared(packet, buffers)? {
            (Translated::Unchanged, _) => self.append_shared(packet.clone()),
            (Translated::Written, records) => {
                self.records.extend_from_slice(records);
                self.end_packet();
            }
        }
        Ok(())
    }

    fn end_packet(&mut self) {
        self.push_fact();
        self.bound_records();
    }

    pub(crate) fn shared_form(&self, id: i32) -> Option<T::SharedForm> {
        self.transform.shared_form(id)
    }

    pub(crate) fn run_form(&self, run: &[u8], subjects: Subjects) -> Option<T::SharedForm> {
        self.transform.run_form(run, subjects)
    }

    pub(crate) fn translate_form(
        &mut self,
        source: &Bytes,
        shape: SharedShape,
        buffers: &mut FrameBuffers<T>,
    ) -> Result<SharedRecords<T::Tally>, NoFrame> {
        buffers.translate_form(&mut self.transform, source, source, shape)
    }

    pub(crate) fn transform_for_frames(&mut self) -> T {
        self.transform.clone_for_frames()
    }

    pub(crate) fn add_tally(&mut self, change: &T::Tally) {
        self.transform.add_tally(change);
    }

    pub(crate) fn append_shared(&mut self, packet: Bytes) {
        self.close_records();
        self.push(OutboundPart::Shared(packet));
        self.push_fact();
    }

    fn push_fact(&mut self) {
        if let Some(fact) = self.transform.take_outbound_fact() {
            self.close_records();
            self.push(OutboundPart::Fact(fact));
        }
    }

    pub(crate) fn sends_inbound_facts(&self) -> bool {
        self.transform.sends_inbound_facts()
    }

    pub(crate) fn take_inbound_fact(&mut self) -> Option<T::InboundFact> {
        self.transform.take_inbound_fact()
    }

    pub(crate) fn append_records(
        &mut self,
        records: Bytes,
        buffers: &mut FrameBuffers<T>,
    ) -> Result<usize, TransformFault> {
        let records = buffers.translate_records(&mut self.transform, records, Subjects::Any)?;
        let count = record_packets(&records).count();
        self.append_translated_records(records);
        Ok(count)
    }

    pub(crate) fn append_prepared(
        &mut self,
        prepare: impl FnOnce(
            &mut T,
            CompressionThreshold,
        ) -> Result<Option<Vec<PreparedPart>>, TransformFault>,
    ) -> Result<bool, TransformFault> {
        let Some(parts) = prepare(&mut self.transform, self.compression)? else {
            return Ok(false);
        };
        self.close_records();
        for part in parts {
            let part = match part {
                PreparedPart::Frame { frame, id } => {
                    self.append_frame(frame, id);
                    continue;
                }
                PreparedPart::Records(records) => OutboundPart::Packets(records),
                PreparedPart::Fact(fact) => OutboundPart::Fact(fact),
            };
            self.push(part);
        }
        Ok(true)
    }

    pub(crate) fn append_packed(
        &mut self,
        packet: &[u8],
        buffers: &mut FrameBuffers<T>,
    ) -> Result<(), AppendError> {
        buffers.translate_onto(
            &mut self.transform,
            packet,
            Subjects::Any,
            &mut self.records,
        )?;
        self.end_packet();
        Ok(())
    }

    pub(crate) fn append_frame(&mut self, frame: Bytes, id: i32) {
        self.close_records();
        self.push(OutboundPart::Framed {
            frames: frame,
            ids: FrameIds::Same(id),
            count: 1,
        });
    }

    pub(crate) fn append_framed(&mut self, found: &FoundFrame<T::Tally>) {
        self.close_records();
        if !found.facts.is_empty() {
            self.push(OutboundPart::Packets(found.facts.clone()));
        }
        self.push(OutboundPart::Framed {
            frames: found.frames.clone(),
            ids: found.ids.clone(),
            count: found.count,
        });
    }

    pub(crate) fn append_translated_records(&mut self, records: Bytes) {
        if !records.is_empty() {
            self.close_records();
            self.push(OutboundPart::Packets(records));
        }
        self.push_fact();
    }

    pub(crate) fn append_deferred(
        &mut self,
        records: Bytes,
        blocks: &mut SharedBlocks<T>,
        buffers: &mut FrameBuffers<T>,
    ) -> Result<usize, TransformFault> {
        let records = self.translate_deferred(records, blocks, buffers)?;
        Ok(self.defer(records))
    }

    pub(crate) fn append_deferred_with(
        &mut self,
        capacity: usize,
        write: impl FnOnce(&mut T, &mut BytesMut) -> Result<(), TransformFault>,
    ) -> Result<usize, TransformFault> {
        let mut records = BytesMut::with_capacity(capacity);
        write(&mut self.transform, &mut records)?;
        Ok(self.defer(records.freeze()))
    }

    fn defer(&mut self, records: Bytes) -> usize {
        let count = record_packets(&records).count();
        let records = (!records.is_empty()).then_some(OutboundPart::Packets(records));
        let fact = self.transform.take_outbound_fact().map(OutboundPart::Fact);
        for part in [records, fact].into_iter().flatten() {
            self.deferred_bytes = self.deferred_bytes.saturating_add(part.len());
            self.deferred.push_back(part);
        }
        count
    }

    pub(crate) fn records_form(&self) -> Option<T::SharedForm> {
        self.transform.records_form()
    }

    fn translate_deferred(
        &mut self,
        source: Bytes,
        blocks: &mut SharedBlocks<T>,
        buffers: &mut FrameBuffers<T>,
    ) -> Result<Bytes, TransformFault> {
        let Some(form) = self.transform.records_form() else {
            return self.translate_block(source, buffers);
        };
        match blocks.find(&source, &form) {
            FoundRecords::Shared(SharedRecords { records, change }) => {
                self.transform.add_tally(&change);
                Ok(records)
            }
            FoundRecords::OfSession => self.translate_block(source, buffers),
            FoundRecords::Unknown => {
                let is_shared = self.transform.shares_records(&source, T::subjects(&source));
                let before = self.transform.tally();
                let records = self.translate_block(source.clone(), buffers)?;
                let shared = is_shared.then(|| SharedRecords {
                    records: records.clone(),
                    change: self.transform.tally_since(&before),
                });
                blocks.hold(source, form, shared);
                Ok(records)
            }
        }
    }

    fn translate_block(
        &mut self,
        block: Bytes,
        buffers: &mut FrameBuffers<T>,
    ) -> Result<Bytes, TransformFault> {
        let subjects = T::subjects(&block);
        buffers.translate_records(&mut self.transform, block, subjects)
    }

    pub(crate) fn end(&mut self, class: CloseClass) {
        self.fence();
        self.push(OutboundPart::End(class));
        self.close();
    }

    pub(crate) fn append_run(
        &mut self,
        run: Bytes,
        subjects: Subjects,
        buffers: &mut FrameBuffers<T>,
    ) -> Result<(), TransformFault> {
        let records = buffers.translate_records(&mut self.transform, run, subjects)?;
        self.append_translated_records(records);
        Ok(())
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
        self.records = BytesMut::new();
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

pub struct TransformLoan<T> {
    pub(crate) lender: u64,
    pub(crate) transform: T,
}

impl<T: FrameTransform + Default> TransformLoan<T> {
    #[must_use]
    pub fn of(lender: u64) -> Self {
        Self {
            lender,
            transform: T::default(),
        }
    }

    pub fn transform(&mut self) -> &mut T {
        &mut self.transform
    }

    #[must_use]
    pub fn lender(&self) -> u64 {
        self.lender
    }

    pub(crate) fn begin(&mut self, lender: &mut WriterQueue<T>) {
        self.transform = mem::take(&mut lender.transform);
    }

    pub(crate) fn end(&mut self, lender: &mut WriterQueue<T>) {
        lender.transform = mem::take(&mut self.transform);
    }
}

fn only_record(records: &[u8]) -> Option<&[u8]> {
    let mut packets = record_packets(records);
    let packet = packets.next()?.ok()?;
    packets.next().is_none().then_some(packet)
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

pub(crate) struct FrameWriter<T: FrameTransform = Identity> {
    chunks: FrameChunks,
    hooked: Option<Hooked>,
    compression: CompressionThreshold,
    transform: T,
    buffers: Option<Box<FrameBuffers<T>>>,
    closer: Option<Closer>,
    frames: u64,
    work: usize,
}

impl<T: FrameTransform> FrameWriter<T> {
    pub(crate) fn new(
        encoder: PacketEncoder,
        compression: CompressionThreshold,
        transform: T,
    ) -> Self {
        Self {
            chunks: FrameChunks::new(encoder),
            hooked: None,
            compression,
            transform,
            buffers: None,
            closer: None,
            frames: 0,
            work: 0,
        }
    }

    pub(crate) fn with_frame_hook(mut self, hook: Option<FrameHook>) -> Self {
        self.hooked = hook.map(Hooked::new);
        self
    }

    pub(crate) fn with_cipher(mut self, cipher: Option<StreamEncryptor>) -> Self {
        self.chunks = self.chunks.with_cipher(cipher);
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
        self.chunks.iter()
    }

    pub(crate) fn take_frames(&mut self) -> u64 {
        mem::take(&mut self.frames)
    }

    pub(crate) fn clear(&mut self) {
        self.chunks.clear();
    }

    pub(crate) async fn write_to<W: AsyncWrite + Unpin>(
        &mut self,
        writer: &mut W,
        sent: impl FnMut(usize),
    ) -> io::Result<()> {
        self.chunks.write_to(writer, sent).await
    }

    pub(crate) fn release_idle_buffers(&mut self) {
        self.chunks.release_buffers();
        if let Some(hooked) = &mut self.hooked {
            hooked.release_scratch();
        }
        self.buffers = None;
        self.chunks.shrink_to(PARTS_KEPT_WHILE_IDLE);
    }

    pub(crate) fn frame(&mut self, batch: OutboundBatch) -> Option<Stop> {
        let copied = self.copied_len(&batch);
        if copied > 0 {
            self.chunks.reserve(copied);
        }
        let stop = self.frame_parts(batch);
        self.end_batch();
        stop
    }

    fn copied_len(&self, batch: &OutboundBatch) -> usize {
        batch.parts.iter().fold(0, |total, part| match part {
            OutboundPart::Packets(_) => total.saturating_add(part.len()),
            OutboundPart::Shared(_) | OutboundPart::Headed(..) => total
                .saturating_add(part.len())
                .saturating_add(RECORD_LENGTH_BYTES),
            OutboundPart::Framed { .. } if self.chunks.is_encrypted() => {
                total.saturating_add(part.len())
            }
            _ => total,
        })
    }

    pub(crate) fn works_at_least(&self, batch: &OutboundBatch, limit: usize) -> bool {
        if batch.bytes() < limit {
            return false;
        }
        let mut framing = self.framing_work();
        let mut total = 0_usize;
        batch.parts.iter().any(|part| {
            let packets = match part {
                OutboundPart::Packets(records) => framing.of_records(records),
                OutboundPart::Shared(packet) => framing.of_packet(packet.len()),
                _ => 0,
            };
            total = total
                .saturating_add(framing.of_part(part))
                .saturating_add(packets);
            match part {
                OutboundPart::Compression(threshold) => framing.compression = *threshold,
                OutboundPart::Cipher(_) => framing.is_encrypted = true,
                _ => {}
            }
            total >= limit
        })
    }

    fn framing_work(&self) -> FramingWork {
        FramingWork {
            is_encrypted: self.chunks.is_encrypted(),
            compression: self.compression,
        }
    }

    fn end_batch(&mut self) {
        self.chunks.end_batch();
        if let Some(hooked) = &mut self.hooked {
            hooked.release_compressor();
        }
    }

    fn frame_parts(&mut self, batch: OutboundBatch) -> Option<Stop> {
        for part in batch.parts {
            self.work = self.work.saturating_add(self.framing_work().of_part(&part));
            let stop = match part {
                OutboundPart::Packets(records) => {
                    record_packets(&records).find_map(|packet| match packet {
                        Ok(packet) => self.append(packet),
                        Err(truncated) => Some(self.refuse(truncated.into())),
                    })
                }
                OutboundPart::Shared(packet) => self.append(&packet),
                OutboundPart::Framed { frames, ids, count } => {
                    let id = ids.same();
                    let appended = self.append_shared(frames, ids);
                    self.framed(appended, id, count)
                }
                OutboundPart::Headed(head, body) => {
                    let appended = match &mut self.hooked {
                        Some(hooked) => hooked.append_headed(&mut self.chunks, &head, &body),
                        None => self.chunks.append_headed(&head, &body),
                    };
                    self.framed(appended, Some(head.id()), 1)
                }
                OutboundPart::Fact(fact) => {
                    let applied = self.transform.apply_outbound_fact(fact);
                    applied.err().map(|fault| self.refuse(fault))
                }
                OutboundPart::Compression(threshold) => {
                    self.compression = threshold;
                    None
                }
                OutboundPart::Cipher(key) => {
                    self.chunks.switch_cipher(&key);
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
        } = &mut **self.buffers.get_or_insert_default();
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
        let packet = self
            .transform
            .connection_packet(state, native, &mut translation.buffers);
        let appended = append_packet(&mut self.hooked, &mut self.chunks, packet, self.compression);
        let stop = self.framed(appended, None, 1);
        self.end_batch();
        stop
    }

    fn append(&mut self, packet: &[u8]) -> Option<Stop> {
        let FrameBuffers {
            translated,
            translation,
        } = &mut **self.buffers.get_or_insert_default();
        translated.clear();
        match self
            .transform
            .frame(packet, translated, &mut translation.buffers)
        {
            Ok(Translated::Unchanged) => self.encode(packet),
            Ok(Translated::Written) => {
                let written = mem::take(translated);
                let stop = record_packets(&written).find_map(|packet| match packet {
                    Ok(packet) => self.encode(packet),
                    Err(truncated) => Some(self.refuse(truncated.into())),
                });
                self.buffers.get_or_insert_default().translated = written;
                stop
            }
            Err(fault) => Some(self.refuse(fault)),
        }
    }

    fn refuse(&mut self, fault: TransformFault) -> Stop {
        self.end(EndReason::Transform(fault), CloseClass::Internal)
    }

    fn encode(&mut self, packet: &[u8]) -> Option<Stop> {
        self.work = self
            .work
            .saturating_add(self.framing_work().of_packet(packet.len()));
        let appended = append_packet(&mut self.hooked, &mut self.chunks, packet, self.compression);
        self.framed(appended, packet_id(packet), 1)
    }

    fn append_shared(&mut self, frames: Bytes, ids: FrameIds) -> Result<(), FrameError> {
        if let Some(hooked) = &mut self.hooked {
            return hooked.append_shared(&mut self.chunks, frames, ids, self.compression);
        }
        self.chunks.push_shared(frames);
        Ok(())
    }

    fn framed(
        &mut self,
        appended: Result<(), FrameError>,
        id: Option<i32>,
        count: u32,
    ) -> Option<Stop> {
        match appended {
            Ok(()) => {
                self.frames = self.frames.saturating_add(count.into());
                if let Some(id) = id {
                    self.observe(id);
                }
                None
            }
            Err(error) => Some(self.end(
                EndReason::Budget(Budget::Output(error)),
                CloseClass::Internal,
            )),
        }
    }

    fn observe(&mut self, id: i32) {
        if let Some(closer) = &mut self.closer {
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
        let buffers = self.buffers.get_or_insert_default();
        let body =
            self.transform
                .connection_packet(state, native, &mut buffers.translation.buffers);
        match self.chunks.append_uncompressed(body, self.compression) {
            Ok(()) => self.frames = self.frames.saturating_add(1),
            Err(error) => warn!("the disconnect could not be framed: {error:#}"),
        }
    }
}

pub type StartFraming<T> = fn(FramingJob<T>) -> Result<(), FramingJob<T>>;

pub struct Framing<T: FrameTransform> {
    pub hook: Option<FrameHook>,
    pub start: Option<StartFraming<T>>,
}

impl<T: FrameTransform> Default for Framing<T> {
    fn default() -> Self {
        Self {
            hook: None,
            start: None,
        }
    }
}

pub struct FramingJob<T: FrameTransform> {
    writer: Box<FrameWriter<T>>,
    batch: OutboundBatch,
    planned: Instant,
    answer: oneshot::Sender<FramedBatch<T>>,
}

pub(crate) struct FramedBatch<T: FrameTransform> {
    pub(crate) writer: Box<FrameWriter<T>>,
    pub(crate) stop: Option<Stop>,
    pub(crate) time: PoolTime,
    pub(crate) work: usize,
}

impl<T: FrameTransform> FramedBatch<T> {
    pub(crate) fn new(
        mut writer: Box<FrameWriter<T>>,
        batch: OutboundBatch,
        planned: Instant,
    ) -> Self {
        let (stop, time) = PoolTime::measure(planned, || writer.frame(batch));
        let work = mem::take(&mut writer.work);
        Self {
            writer,
            stop,
            time,
            work,
        }
    }
}

impl<T: FrameTransform> FramingJob<T> {
    pub(crate) fn new(
        writer: Box<FrameWriter<T>>,
        batch: OutboundBatch,
    ) -> (Self, oneshot::Receiver<FramedBatch<T>>) {
        let (answer, framed) = oneshot::channel();
        let job = Self {
            writer,
            batch,
            planned: Instant::now(),
            answer,
        };
        (job, framed)
    }

    pub(crate) fn into_parts(self) -> (Box<FrameWriter<T>>, OutboundBatch) {
        (self.writer, self.batch)
    }

    pub fn run(self) {
        let framed = FramedBatch::new(self.writer, self.batch, self.planned);
        let _ = self.answer.send(framed);
    }
}

#[derive(Clone, Copy)]
struct FramingWork {
    is_encrypted: bool,
    compression: CompressionThreshold,
}

impl FramingWork {
    fn of_part(self, part: &OutboundPart) -> usize {
        if self.is_encrypted { part.len() } else { 0 }
    }

    fn of_packet(self, len: usize) -> usize {
        if !self.is_encrypted && self.compression.compresses(len) {
            len
        } else {
            0
        }
    }

    fn of_records(self, records: &[u8]) -> usize {
        if self.of_packet(records.len()) == 0 {
            return 0;
        }
        record_packets(records)
            .flatten()
            .map(|packet| self.of_packet(packet.len()))
            .sum()
    }
}

fn append_packet(
    hooked: &mut Option<Hooked>,
    chunks: &mut FrameChunks,
    packet: &[u8],
    compression: CompressionThreshold,
) -> Result<(), FrameError> {
    match hooked {
        Some(hooked) => hooked.append_packet(chunks, packet, compression),
        None => chunks.append_packet(packet, compression),
    }
}

#[cfg(not(target_family = "wasm"))]
pub struct OutboundReceiver {
    batches: flume::Receiver<Handed>,
    frames: FrameWriter,
    _end: EndReport,
}

#[cfg(not(target_family = "wasm"))]
impl OutboundReceiver {
    pub(crate) fn new(batches: flume::Receiver<Handed>, end: EndReport) -> Self {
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

    pub fn try_recv(&mut self) -> Result<Bytes, flume::TryRecvError> {
        loop {
            let Handed::Batch(batch) = self.batches.try_recv()? else {
                return Err(flume::TryRecvError::Disconnected);
            };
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
                write_raw_record(records, packet).unwrap();
            }
            Ok(Translated::Written)
        }
    }

    impl FrameTransform for Twice {
        type Buffers = ();
        type SharedForm = ();
        type Tally = ();

        type InboundFact = ();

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
            _subjects: Subjects,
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
                OutboundPart::Packets(records) => Some(records.clone()),
                _ => None,
            })
            .collect()
    }

    fn configuration_close()
    -> mcrs_minecraft_protocol::configuration::ClientboundDisconnect<'static> {
        use mcrs_minecraft_protocol::Decode;
        let mut nbt = Vec::new();
        mcrs_minecraft_text::Text::<mcrs_minecraft_text::ItemHover>::from("closed")
            .encode(&mut nbt)
            .unwrap();
        mcrs_minecraft_protocol::configuration::ClientboundDisconnect {
            reason: mcrs_minecraft_text::RawText::decode(&mut nbt.as_slice())
                .unwrap()
                .into_owned(),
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
    fn frame_012_a_failed_hook_ends_the_session_with_the_internal_text() {
        let bodies = DisconnectBodies::default()
            .with(CloseClass::Internal, &configuration_close())
            .unwrap();
        let mut writer = FrameWriter::new(PacketEncoder::new(), CompressionThreshold(0), Identity)
            .with_disconnect(Some(bodies), EndpointProfile::NATIVE)
            .with_frame_hook(Some(|_, _| {}));
        let mut queue = WriterQueue::<Identity>::default();
        queue.append_framed(&FoundFrame {
            facts: Bytes::new(),
            frames: Bytes::from_static(&[2, 0, 0]),
            ids: FrameIds::Same(login::ClientboundLoginFinished::ID),
            count: 1,
            change: (),
        });
        queue.login_acknowledged();
        queue
            .append(&keep_alive(1), &mut FrameBuffers::default())
            .unwrap();
        queue.close();

        let mut stop = None;
        while let Some(batch) = queue.pop() {
            stop = stop.or(writer.frame(batch));
        }
        let wire: Vec<u8> = writer.chunks().flatten().copied().collect();
        let mut close = PacketEncoder::new();
        close
            .append_packet(&configuration_close(), CompressionThreshold(i32::MAX))
            .unwrap();
        assert_eq!(
            stop,
            Some(Stop::Ended(EndReason::Budget(Budget::Output(
                FrameError::ZeroLength
            ))))
        );
        assert_eq!(wire, [&[2, 0, 0], close.framed()].concat());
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
        queue.append_framed(&FoundFrame {
            facts: Bytes::new(),
            frames: Bytes::from_static(&[3, 0xAA, 0xBB, 0xCC]),
            ids: FrameIds::Same(0x2a),
            count: 1,
            change: (),
        });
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
            .append_deferred(
                entities.clone(),
                &mut SharedBlocks::default(),
                &mut FrameBuffers::default(),
            )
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
                .append_deferred(
                    records.clone(),
                    &mut SharedBlocks::default(),
                    &mut FrameBuffers::default(),
                )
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
            .append_deferred(
                entities.clone(),
                &mut SharedBlocks::default(),
                &mut FrameBuffers::default(),
            )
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
                .append_deferred(
                    entity_records(4, 1),
                    &mut SharedBlocks::default(),
                    &mut FrameBuffers::default()
                )
                .unwrap(),
            2
        );
        let mut buffers = FrameBuffers::default();
        let record = ordered_record(5);
        let packet = Bytes::copy_from_slice(record.get(RECORD_LENGTH_BYTES..).unwrap());
        let (translated, _) = queue.translate_shared(&packet, &mut buffers).unwrap();
        assert_eq!(translated, Translated::Written);
        queue.append_unframed(&packet, &mut buffers).unwrap();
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
        writer.chunks.end_batch();
        writer.clear();
        let mut buffers = FrameBuffers::default();

        let before = allocations();
        let translated = buffers
            .translate_records(&mut Identity, records.clone(), Subjects::Any)
            .unwrap();
        let (shared, _) = queue.translate_shared(packet, &mut buffers).unwrap();
        let framed = writer.append(packet);
        assert_eq!(allocations() - before, 0);
        assert_eq!(translated.as_ptr(), records.as_ptr());
        assert_eq!(shared, Translated::Unchanged);
        assert_eq!(framed, None);
    }

    const LARGE_BODY: usize = 16 * 1024;

    fn release_after_a_batch<T: FrameTransform>(
        name: &str,
        transform: T,
        compression: CompressionThreshold,
        body: &[u8],
    ) {
        let mut queue = WriterQueue::<Identity>::default();
        queue.append_shared(Bytes::copy_from_slice(body));
        queue.close();
        let mut writer = FrameWriter::new(PacketEncoder::new(), compression, transform);
        assert_eq!(writer.frame(queue.pop().unwrap()), None);
        writer.clear();
        assert!(writer.buffers.is_some(), "{name}");
        writer.release_idle_buffers();
        assert!(writer.chunks.encoder.is_none(), "{name}");
        assert!(
            writer
                .hooked
                .as_ref()
                .is_none_or(|hooked| !hooked.holds_scratch()),
            "{name}"
        );
        assert!(writer.buffers.is_none(), "{name}");
    }

    #[test]
    fn an_idle_writer_gives_up_every_buffer() {
        let off = CompressionThreshold(-1);
        let small = vec![1; 1024];
        let large = vec![1; LARGE_BODY + 1];
        let mut noise = 1u32;
        let incompressible: Vec<u8> = large
            .iter()
            .map(|_| {
                noise = noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                noise.to_be_bytes()[0]
            })
            .collect();
        release_after_a_batch("small", Identity, off, &small);
        release_after_a_batch("small translated", Twice, off, &small);
        release_after_a_batch("large", Identity, off, &large);
        release_after_a_batch(
            "large compressed",
            Identity,
            CompressionThreshold(256),
            &incompressible,
        );
        release_after_a_batch("large translated", Twice, off, &large);
    }
}
