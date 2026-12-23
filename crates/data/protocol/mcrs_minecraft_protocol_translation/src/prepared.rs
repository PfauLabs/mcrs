use std::collections::HashMap;

use mcrs_minecraft_protocol::bytes::{Bytes, BytesMut};
use mcrs_minecraft_protocol::frame::TransformFault;
use mcrs_minecraft_protocol::translate_records;
use mcrs_minecraft_protocol_translation_core::{Counters, RegistryFacts};

use crate::hop::Hop;
use crate::session::{HopStates, Session, TranslationBuffers};
use crate::transform::{Role, Transform, queued};

#[derive(Debug)]
struct Prepared {
    counters: Counters,
    registries: RegistryFacts,
    states: HopStates,
    records: Result<Bytes, TransformFault>,
}

#[derive(Debug)]
pub struct PreparedConfiguration {
    native: Bytes,
    translated: HashMap<Hop, Prepared>,
}

impl PreparedConfiguration {
    #[must_use]
    pub fn new(native: Bytes) -> Self {
        Self {
            native,
            translated: HashMap::new(),
        }
    }

    pub fn install(&mut self, transform: &mut Transform) -> Result<Bytes, TransformFault> {
        let Transform::Translated(hop, session, role) = transform else {
            return Ok(self.native.clone());
        };
        *role = Some(Role::Queue);
        if !session.is_unconfigured() {
            return translate(*hop, session, &self.native);
        }
        let prepared = self
            .translated
            .entry(*hop)
            .or_insert_with(|| prepare(*hop, Session::clone(session), &self.native));
        session.shared.counters.add(prepared.counters);
        let records = prepared.records.clone()?;
        session.shared.registries.clone_from(&prepared.registries);
        session.states.clone_from(&prepared.states);
        Ok(records)
    }
}

fn prepare(hop: Hop, mut session: Session, native: &Bytes) -> Prepared {
    session.shared.counters = Counters::default();
    let records = translate(hop, &mut session, native);
    Prepared {
        counters: session.shared.counters,
        registries: session.shared.registries,
        states: session.states,
        records,
    }
}

fn translate(hop: Hop, session: &mut Session, native: &Bytes) -> Result<Bytes, TransformFault> {
    let mut buffers = TranslationBuffers::default();
    let records = translate_records(native.clone(), &mut BytesMut::new(), |packet, out| {
        queued(hop, session, packet, out, &mut buffers)
    })?;
    Ok(Bytes::copy_from_slice(&records))
}
