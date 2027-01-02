use std::collections::{HashMap, HashSet};

use alloc::string::{String, ToString};
use alloc::vec::Vec;

use mcrs_minecraft_protocol::bytes::{Bytes, BytesMut};
use mcrs_minecraft_protocol::configuration::{ClientboundRegistryData, ClientboundUpdateTags};
use mcrs_minecraft_protocol::frame::{FaultKind, FrameError, PreparedPart, TransformFault};
use mcrs_minecraft_protocol::{
    CompressionThreshold, Packet, PacketEncoder, PacketError, RECORD_LENGTH_BYTES, record_packets,
    translate_records, write_record,
};
use mcrs_minecraft_protocol_translation_core::{
    Counters, Frame, Phase, RegistryFacts, Schema, TranslateError, decode_registry_data, put_raw,
    split_id,
};
use mcrs_minecraft_wire::Encode;

use crate::hop::Hop;
use crate::known_packs::{PacketIds, put_packet};
use crate::route::RouteTable;
use crate::session::{Session, TranslationBuffers};
use crate::short_tags::{ShortTags, UpdateTags};
use crate::states::HopStates;
use crate::transform::{Role, Transform, fault_of, queued};

#[derive(Debug)]
pub enum PushError {
    Encode(PacketError),
    Shorten(TransformFault),
}

impl From<PacketError> for PushError {
    fn from(error: PacketError) -> Self {
        Self::Encode(error)
    }
}

impl From<FrameError> for PushError {
    fn from(error: FrameError) -> Self {
        Self::Encode(error.into())
    }
}

impl From<TransformFault> for PushError {
    fn from(fault: TransformFault) -> Self {
        Self::Shorten(fault)
    }
}

impl core::fmt::Display for PushError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Encode(error) => error.fmt(f),
            Self::Shorten(fault) => write!(f, "the tags are not shortened: {fault:?}"),
        }
    }
}

impl core::error::Error for PushError {}

#[derive(Debug)]
pub struct PreparedVersion {
    hop: Hop,
    counters: Counters,
    registries: RegistryFacts,
    states: HopStates,
    parts: Result<Vec<PreparedPart>, TransformFault>,
}

#[derive(Debug)]
enum Entry {
    Running,
    Ready(Box<PreparedVersion>),
}

#[derive(Clone, Debug)]
enum Source {
    Whole(Bytes),
    ByReference { full: Bytes, by_reference: Bytes },
    Shortened { full: Bytes, short: Bytes },
}

#[derive(Debug)]
pub struct PreparedConfiguration {
    threshold: CompressionThreshold,
    update_tags: UpdateTags,
    records: Vec<Source>,
    frames: Vec<PreparedPart>,
    translated: HashMap<Hop, Entry>,
}

pub struct PreparedConfigurationBuilder {
    threshold: CompressionThreshold,
    update_tags: UpdateTags,
    encoder: PacketEncoder,
    records: Vec<Source>,
    frames: Vec<PreparedPart>,
}

#[derive(Debug)]
pub enum Installed {
    Parts(Vec<PreparedPart>),
    Start(Box<PrepareJob>),
    Running,
}

#[derive(Debug)]
pub struct PrepareJob {
    hop: Hop,
    session: Session,
    records: Vec<Source>,
    threshold: CompressionThreshold,
    update_tags: UpdateTags,
}

impl PreparedConfigurationBuilder {
    #[must_use]
    pub fn new(threshold: CompressionThreshold) -> Self {
        Self {
            threshold,
            update_tags: UpdateTags::Full,
            encoder: PacketEncoder::new(),
            records: Vec::new(),
            frames: Vec::new(),
        }
    }

    #[must_use]
    pub fn with_update_tags(self, update_tags: UpdateTags) -> Self {
        Self {
            update_tags,
            ..self
        }
    }

    pub fn push<P: Packet + Encode>(&mut self, packet: &P) -> Result<(), PacketError> {
        let record = record_of(packet)?;
        self.push_frame(&record, P::ID)?;
        self.records.push(Source::Whole(record));
        Ok(())
    }

    pub fn push_by_reference<P: Packet + Encode>(
        &mut self,
        by_reference: &P,
        full: &P,
    ) -> Result<(), PacketError> {
        let by_reference = record_of(by_reference)?;
        self.push_frame(&by_reference, P::ID)?;
        self.records.push(Source::ByReference {
            full: record_of(full)?,
            by_reference,
        });
        Ok(())
    }

    pub fn push_update_tags<P: Packet + Encode>(&mut self, packet: &P) -> Result<(), PushError> {
        let full = record_of(packet)?;
        let native = PacketIds {
            registry_data: ClientboundRegistryData::ID,
            update_tags: ClientboundUpdateTags::ID,
        };
        let protocol = Schema::native().protocol();
        let Some(mut short_tags) = ShortTags::new(&self.update_tags, protocol, native) else {
            self.push_frame(&full, P::ID)?;
            self.records.push(Source::Whole(full));
            return Ok(());
        };
        for source in &self.records {
            short_tags.read(source.sent())?;
        }
        let short = short_tags.shorten(full.clone())?;
        self.push_frame(&short, P::ID)?;
        self.records.push(Source::Shortened { full, short });
        Ok(())
    }

    fn push_frame(&mut self, record: &[u8], id: i32) -> Result<(), PacketError> {
        let encoded = record.get(RECORD_LENGTH_BYTES..).unwrap_or_default();
        let frame = frame(&mut self.encoder, encoded, self.threshold)?;
        self.frames.push(PreparedPart::Frame { frame, id });
        Ok(())
    }

    #[must_use]
    pub fn build(self) -> PreparedConfiguration {
        PreparedConfiguration {
            threshold: self.threshold,
            update_tags: self.update_tags,
            records: self.records,
            frames: self.frames,
            translated: HashMap::new(),
        }
    }
}

impl PreparedConfiguration {
    pub fn install(
        &mut self,
        transform: &mut Transform,
        threshold: CompressionThreshold,
    ) -> Result<Installed, TransformFault> {
        let framed = threshold == self.threshold;
        let Transform::Translated(hop, session, role) = transform else {
            return Ok(Installed::Parts(if framed {
                self.frames.clone()
            } else {
                self.records
                    .iter()
                    .map(|source| PreparedPart::Records(source.sent().clone()))
                    .collect()
            }));
        };
        *role = Some(Role::Queue);
        if !framed || !session.is_unconfigured() {
            let mut buffers = TranslationBuffers::default();
            let referenced = Referenced::new(&self.records)?;
            let mut short_tags = short_tags_of(&self.update_tags, session);
            let mut parts = Vec::new();
            for source in &self.records {
                let translated = translate(
                    session,
                    source,
                    &referenced,
                    short_tags.as_mut(),
                    &mut buffers,
                )?;
                if !translated.is_empty() {
                    parts.push(PreparedPart::Records(translated));
                }
                parts.extend(fact_of(session));
            }
            return Ok(Installed::Parts(parts));
        }
        match self.translated.get(hop) {
            Some(Entry::Running) => Ok(Installed::Running),
            Some(Entry::Ready(prepared)) => {
                session.shared.counters.add(prepared.counters);
                let parts = prepared.parts.clone()?;
                session.shared.registries.clone_from(&prepared.registries);
                session.states.clone_from(&prepared.states);
                Ok(Installed::Parts(parts))
            }
            None => {
                self.translated.insert(*hop, Entry::Running);
                Ok(Installed::Start(Box::new(PrepareJob {
                    hop: *hop,
                    session: Session::clone(session),
                    records: self.records.clone(),
                    threshold,
                    update_tags: self.update_tags.clone(),
                })))
            }
        }
    }

    pub fn finish(&mut self, version: PreparedVersion) {
        self.translated
            .insert(version.hop, Entry::Ready(Box::new(version)));
    }
}

impl PrepareJob {
    #[must_use]
    pub fn hop(&self) -> Hop {
        self.hop
    }

    #[must_use]
    pub fn run(self) -> PreparedVersion {
        let Self {
            hop,
            mut session,
            records,
            threshold,
            update_tags,
        } = self;
        session.shared.counters = Counters::default();
        let parts = translate_framed(&mut session, &records, &update_tags, threshold);
        PreparedVersion {
            hop,
            counters: session.shared.counters,
            registries: session.shared.registries,
            states: session.states,
            parts,
        }
    }
}

impl PreparedVersion {
    #[must_use]
    pub fn failed(hop: Hop) -> Self {
        Self {
            hop,
            counters: Counters::default(),
            registries: RegistryFacts::default(),
            states: HopStates::default(),
            parts: Err(TransformFault {
                id: -1,
                kind: FaultKind::Internal,
            }),
        }
    }
}

fn frame(
    encoder: &mut PacketEncoder,
    packet: &[u8],
    threshold: CompressionThreshold,
) -> Result<Bytes, FrameError> {
    encoder.clear();
    encoder.append_encoded(packet, threshold)?;
    Ok(Bytes::copy_from_slice(encoder.framed()))
}

fn fact_of(session: &mut Session) -> Option<PreparedPart> {
    let fact = session.shared.registries.writer.take()?;
    Some(PreparedPart::Fact(fact))
}

fn record_of(packet: &(impl Packet + Encode)) -> Result<Bytes, PacketError> {
    let mut record = BytesMut::new();
    write_record(&mut record, packet)?;
    Ok(Bytes::copy_from_slice(&record))
}

impl Source {
    fn sent(&self) -> &Bytes {
        match self {
            Self::Whole(record) => record,
            Self::ByReference { by_reference, .. } => by_reference,
            Self::Shortened { short, .. } => short,
        }
    }

    fn full(&self) -> &Bytes {
        match self {
            Self::Whole(record) => record,
            Self::ByReference { full, .. } | Self::Shortened { full, .. } => full,
        }
    }
}

#[derive(Default)]
struct Referenced(HashMap<String, HashSet<String>>);

impl Referenced {
    fn new(records: &[Source]) -> Result<Self, TransformFault> {
        let mut referenced = Self::default();
        for record in records.iter().filter_map(|source| match source {
            Source::ByReference { by_reference, .. } => Some(by_reference),
            Source::Whole(_) | Source::Shortened { .. } => None,
        }) {
            for packet in record_packets(record) {
                let packet = packet?;
                referenced
                    .read(packet)
                    .map_err(|error| fault_of(packet, error))?;
            }
        }
        Ok(referenced)
    }

    fn read(&mut self, packet: &[u8]) -> Result<(), TranslateError> {
        let Frame { body, .. } = split_id(packet)?;
        let ClientboundRegistryData { registry, entries } = decode_registry_data(body)?;
        let names = entries
            .iter()
            .filter(|entry| entry.data.is_none())
            .map(|entry| entry.id.to_string())
            .collect();
        self.0.insert(registry.to_string(), names);
        Ok(())
    }

    fn shorten(&self, table: &RouteTable, records: &[u8]) -> Result<Vec<u8>, TransformFault> {
        let mut out = Vec::with_capacity(records.len());
        for packet in record_packets(records) {
            let packet = packet?;
            self.shorten_packet(table, packet, &mut out)
                .map_err(|error| fault_of(packet, error))?;
        }
        Ok(out)
    }

    fn shorten_packet(
        &self,
        table: &RouteTable,
        packet: &[u8],
        out: &mut Vec<u8>,
    ) -> Result<(), TranslateError> {
        let Frame { id, body } = split_id(packet)?;
        if id != table.known_packs.registry_data {
            return put_raw(out, packet);
        }
        let mut data = decode_registry_data(body)?;
        let registry = data.registry.to_string();
        let Some(names) = self.0.get(&registry) else {
            return put_raw(out, packet);
        };
        for entry in &mut data.entries {
            let name = entry.id.to_string();
            if names.contains(&name) && table.client_holds_entry(&registry, &name) {
                entry.data = None;
            }
        }
        put_packet(out, id, &data)
    }
}

fn translate(
    session: &mut Session,
    source: &Source,
    referenced: &Referenced,
    short_tags: Option<&mut ShortTags<'_>>,
    buffers: &mut TranslationBuffers,
) -> Result<Bytes, TransformFault> {
    let records = translate_records(
        source.full().clone(),
        &mut BytesMut::new(),
        |packet, out| queued(session, packet, out, buffers),
    )?;
    let records = if referenced.0.is_empty() {
        Bytes::copy_from_slice(&records)
    } else {
        referenced.shorten(&session.table, &records)?.into()
    };
    match short_tags {
        Some(short_tags) => short_tags.shorten(records),
        None => Ok(records),
    }
}

fn short_tags_of<'a>(update_tags: &'a UpdateTags, session: &Session) -> Option<ShortTags<'a>> {
    let known_packs = &session.table.known_packs;
    ShortTags::new(
        update_tags,
        known_packs.client_protocol(),
        known_packs.packet_ids(),
    )
}

fn translate_framed(
    session: &mut Session,
    records: &[Source],
    update_tags: &UpdateTags,
    threshold: CompressionThreshold,
) -> Result<Vec<PreparedPart>, TransformFault> {
    let mut buffers = TranslationBuffers::default();
    let mut encoder = PacketEncoder::new();
    let referenced = Referenced::new(records)?;
    let mut short_tags = short_tags_of(update_tags, session);
    let mut parts = Vec::new();
    for source in records {
        let translated = translate(
            session,
            source,
            &referenced,
            short_tags.as_mut(),
            &mut buffers,
        )?;
        for packet in record_packets(&translated) {
            let packet = packet?;
            let id = split_id(packet)
                .map_err(|error| fault_of(packet, error))?
                .id;
            let framed = (id >= 0 && session.shared.phase == Phase::Configuration)
                .then(|| frame(&mut encoder, packet, threshold).ok())
                .flatten();
            parts.push(if let Some(frame) = framed {
                PreparedPart::Frame { frame, id }
            } else {
                let mut record = BytesMut::new();
                put_raw(&mut record, packet).map_err(|error| fault_of(packet, error))?;
                PreparedPart::Records(record.freeze())
            });
        }
        parts.extend(fact_of(session));
    }
    Ok(parts)
}
