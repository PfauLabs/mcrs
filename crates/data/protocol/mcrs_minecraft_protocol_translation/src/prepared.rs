use std::collections::HashMap;

use mcrs_minecraft_protocol::bytes::{Bytes, BytesMut};
use mcrs_minecraft_protocol::frame::{FaultKind, FrameError, PreparedPart, TransformFault};
use mcrs_minecraft_protocol::{
    CompressionThreshold, Encode, Packet, PacketEncoder, PacketError, RECORD_LENGTH_BYTES,
    record_packets, translate_records, write_record,
};
use mcrs_minecraft_protocol_translation_core::{Counters, Phase, RegistryFacts, put_raw, split_id};

use crate::hop::Hop;
use crate::session::{HopStates, Session, TranslationBuffers};
use crate::transform::{Role, Transform, fault_of, queued};

#[derive(Debug)]
struct Prepared {
    counters: Counters,
    registries: RegistryFacts,
    states: HopStates,
    parts: Result<Vec<PreparedPart>, TransformFault>,
}

#[derive(Debug)]
enum Entry {
    Running,
    Ready(Box<Prepared>),
}

#[derive(Debug)]
pub struct PreparedConfiguration {
    threshold: CompressionThreshold,
    records: Vec<Bytes>,
    frames: Vec<PreparedPart>,
    translated: HashMap<Hop, Entry>,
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

#[derive(Debug)]
pub struct PreparedVersion {
    hop: Hop,
    prepared: Prepared,
}

impl PreparedConfiguration {
    #[must_use]
    pub fn new(threshold: CompressionThreshold) -> Self {
        Self {
            threshold,
            records: Vec::new(),
            frames: Vec::new(),
            translated: HashMap::new(),
        }
    }

    pub fn push<P: Packet + Encode>(&mut self, packet: &P) -> Result<(), PacketError> {
        let mut record = BytesMut::new();
        write_record(&mut record, packet)?;
        let encoded = record.get(RECORD_LENGTH_BYTES..).unwrap_or_default();
        let frame = frame(&mut PacketEncoder::new(), encoded, self.threshold)?;
        self.frames.push(PreparedPart::Frame { frame, id: P::ID });
        self.records.push(Bytes::copy_from_slice(&record));
        Ok(())
    }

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
                let translated = translate(*hop, session, record, &mut buffers)?;
                if !translated.is_empty() {
                    parts.push(PreparedPart::Records(translated));
                }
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
            .insert(version.hop, Entry::Ready(Box::new(version.prepared)));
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
        let parts = translate_framed(hop, &mut session, &records, threshold);
        PreparedVersion {
            hop,
            prepared: Prepared {
                counters: session.shared.counters,
                registries: session.shared.registries,
                states: session.states,
                parts,
            },
        }
    }
}

impl PreparedVersion {
    #[must_use]
    pub fn failed(hop: Hop) -> Self {
        Self {
            hop,
            prepared: Prepared {
                counters: Counters::default(),
                registries: RegistryFacts::default(),
                states: HopStates::default(),
                parts: Err(TransformFault {
                    id: -1,
                    kind: FaultKind::Internal,
                }),
            },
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

fn translate(
    hop: Hop,
    session: &mut Session,
    record: &Bytes,
    buffers: &mut TranslationBuffers,
) -> Result<Bytes, TransformFault> {
    let records = translate_records(record.clone(), &mut BytesMut::new(), |packet, out| {
        queued(hop, session, packet, out, buffers)
    })?;
    Ok(Bytes::copy_from_slice(&records))
}

fn translate_framed(
    hop: Hop,
    session: &mut Session,
    records: &[Bytes],
    threshold: CompressionThreshold,
) -> Result<Vec<PreparedPart>, TransformFault> {
    let mut buffers = TranslationBuffers::default();
    let mut encoder = PacketEncoder::new();
    let mut parts = Vec::new();
    for record in records {
        let translated = translate(hop, session, record, &mut buffers)?;
        for packet in record_packets(&translated) {
            let packet = packet?;
            let id = split_id(packet)
                .map_err(|error| fault_of(packet, error))?
                .id;
            if session.shared.phase != Phase::Configuration {
                return Err(TransformFault {
                    id,
                    kind: FaultKind::InvalidState,
                });
            }
            parts.push(if id >= 0 {
                let frame =
                    frame(&mut encoder, packet, threshold).map_err(|error| TransformFault {
                        id,
                        kind: FaultKind::Frame(error),
                    })?;
                PreparedPart::Frame { frame, id }
            } else {
                let mut record = BytesMut::new();
                put_raw(&mut record, packet).map_err(|error| fault_of(packet, error))?;
                PreparedPart::Records(record.freeze())
            });
        }
    }
    Ok(parts)
}
