use std::collections::HashMap;

use mcrs_minecraft_protocol::bytes::{Bytes, BytesMut};
use mcrs_minecraft_protocol::frame::{FaultKind, FrameError, PreparedPart, TransformFault};
use mcrs_minecraft_protocol::{
    CompressionThreshold, Encode, Packet, PacketEncoder, PacketError, RECORD_LENGTH_BYTES,
    record_packets, translate_records, write_record,
};
use mcrs_minecraft_protocol_translation_core::{Counters, Phase, RegistryFacts, put_raw, split_id};

use crate::hop::Hop;
use crate::session::{Session, TranslationBuffers};
use crate::states::HopStates;
use crate::transform::{Role, Transform, fault_of, queued};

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

#[derive(Debug)]
pub struct PreparedConfiguration {
    threshold: CompressionThreshold,
    records: Vec<Bytes>,
    frames: Vec<PreparedPart>,
    translated: HashMap<Hop, Entry>,
}

pub struct PreparedConfigurationBuilder {
    threshold: CompressionThreshold,
    encoder: PacketEncoder,
    records: Vec<Bytes>,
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
    records: Vec<Bytes>,
    threshold: CompressionThreshold,
}

impl PreparedConfigurationBuilder {
    #[must_use]
    pub fn new(threshold: CompressionThreshold) -> Self {
        Self {
            threshold,
            encoder: PacketEncoder::new(),
            records: Vec::new(),
            frames: Vec::new(),
        }
    }

    pub fn push<P: Packet + Encode>(&mut self, packet: &P) -> Result<(), PacketError> {
        let mut record = BytesMut::new();
        write_record(&mut record, packet)?;
        let encoded = record.get(RECORD_LENGTH_BYTES..).unwrap_or_default();
        let frame = frame(&mut self.encoder, encoded, self.threshold)?;
        self.frames.push(PreparedPart::Frame { frame, id: P::ID });
        self.records.push(Bytes::copy_from_slice(&record));
        Ok(())
    }

    #[must_use]
    pub fn build(self) -> PreparedConfiguration {
        PreparedConfiguration {
            threshold: self.threshold,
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
                    .cloned()
                    .map(PreparedPart::Records)
                    .collect()
            }));
        };
        *role = Some(Role::Queue);
        if !framed || !session.is_unconfigured() {
            let mut buffers = TranslationBuffers::default();
            let mut parts = Vec::new();
            for record in &self.records {
                let translated = translate(session, record, &mut buffers)?;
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
        } = self;
        session.shared.counters = Counters::default();
        let parts = translate_framed(&mut session, &records, threshold);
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

fn translate(
    session: &mut Session,
    record: &Bytes,
    buffers: &mut TranslationBuffers,
) -> Result<Bytes, TransformFault> {
    let records = translate_records(record.clone(), &mut BytesMut::new(), |packet, out| {
        queued(session, packet, out, buffers)
    })?;
    Ok(Bytes::copy_from_slice(&records))
}

fn translate_framed(
    session: &mut Session,
    records: &[Bytes],
    threshold: CompressionThreshold,
) -> Result<Vec<PreparedPart>, TransformFault> {
    let mut buffers = TranslationBuffers::default();
    let mut encoder = PacketEncoder::new();
    let mut parts = Vec::new();
    for record in records {
        let translated = translate(session, record, &mut buffers)?;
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
