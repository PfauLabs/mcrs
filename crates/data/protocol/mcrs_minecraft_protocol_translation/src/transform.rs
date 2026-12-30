use alloc::boxed::Box;
use alloc::vec::Vec;
use core::mem;

use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_protocol::bytes::{Bytes, BytesMut};
use mcrs_minecraft_protocol::frame::{
    FrameTransform, PacketFrame, Subjects, TransformFault, Translated,
};
use mcrs_minecraft_protocol::{ConnectionState, record_packets};
use mcrs_minecraft_protocol_clientbound::packet_ids::v778::play_clientbound;
use mcrs_minecraft_protocol_translation_core::{
    Counters, DownScope, ReaderFacts, TranslateError, record_frames, split_id,
};

use crate::chain;
use crate::hop::Hop;
use crate::introduction::Introduction;
use crate::session::{Session, TranslationBuffers};

#[derive(Clone, Debug, Default)]
pub enum Transform {
    #[default]
    Native,
    Translated(Hop, Box<Session>, Option<Role>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Queue,
    Writer,
    Reader,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SharedForm {
    Native,
    Packet {
        protocol: i32,
    },
    Chunk {
        protocol: i32,
        hashed_seed: Option<i64>,
        level_min_y: i32,
        level_height: i32,
        biome_count: usize,
    },
}

impl Transform {
    #[must_use]
    pub fn counters(&self) -> Option<Counters> {
        match self {
            Self::Native => None,
            Self::Translated(_, session, _) => Some(session.shared.counters),
        }
    }
}

impl Drop for Transform {
    fn drop(&mut self) {
        let Self::Translated(hop, session, Some(role)) = self else {
            return;
        };
        if session.shared.counters == Counters::default() {
            return;
        }
        let Counters {
            translated,
            dropped,
            degraded,
            pruned,
            emulated,
            entity_cap_reached,
            resynced,
        } = session.shared.counters;
        tracing::info!(
            hop = ?hop,
            copy = ?role,
            translated,
            dropped,
            degraded,
            pruned,
            emulated,
            entity_cap_reached,
            resynced,
            "translated session ended"
        );
    }
}

pub(crate) fn queued(
    session: &mut Session,
    packet: &[u8],
    records: &mut BytesMut,
    buffers: &mut TranslationBuffers,
) -> Result<Translated, TransformFault> {
    chain::down(session, packet, records, buffers).map_err(|error| fault_of(packet, error))
}

pub(crate) fn fault_of(packet: &[u8], error: TranslateError) -> TransformFault {
    let id = split_id(packet).map_or(-1, |frame| frame.id);
    TransformFault {
        id,
        kind: error.into(),
    }
}

impl FrameTransform for Transform {
    type Buffers = TranslationBuffers;

    type SharedForm = SharedForm;

    type Tally = Counters;

    type InboundFact = ReaderFacts;

    #[inline]
    fn inbound(
        &mut self,
        frame: &PacketFrame,
        out: &mut Vec<PacketFrame>,
        buffers: &mut TranslationBuffers,
    ) -> Result<Translated, TransformFault> {
        match self {
            Self::Native => Ok(Translated::Unchanged),
            Self::Translated(_, session, role) => {
                *role = Some(Role::Reader);
                chain::up(session, frame, out, buffers).map_err(|error| TransformFault {
                    id: frame.id,
                    kind: error.into(),
                })
            }
        }
    }

    #[inline]
    fn outbound(
        &mut self,
        packet: &[u8],
        subjects: Subjects,
        records: &mut BytesMut,
        buffers: &mut TranslationBuffers,
    ) -> Result<Translated, TransformFault> {
        match self {
            Self::Native => Ok(Translated::Unchanged),
            Self::Translated(_, session, role) => {
                *role = Some(Role::Queue);
                session.shared.subjects = session.known_subjects(subjects);
                let written = queued(session, packet, records, buffers);
                session.shared.subjects = Subjects::Any;
                written
            }
        }
    }

    #[inline]
    fn frame(
        &mut self,
        packet: &[u8],
        records: &mut BytesMut,
        buffers: &mut TranslationBuffers,
    ) -> Result<Translated, TransformFault> {
        match self {
            Self::Native => Ok(Translated::Unchanged),
            Self::Translated(_, session, role) => {
                *role = Some(Role::Writer);
                chain::session_down(session, packet, records, buffers)
                    .map_err(|error| fault_of(packet, error))
            }
        }
    }

    fn records_form(&self) -> Option<SharedForm> {
        let Self::Translated(hop, session, _) = self else {
            return None;
        };
        let protocol = hop.profile()?.protocol();
        session
            .shares_versions()
            .then_some(SharedForm::Packet { protocol })
    }

    fn subjects(records: &[u8]) -> Subjects {
        let mut in_bundle = false;
        let mut only_players = true;
        let mut introduction = Introduction::default();
        let mut introduces = true;
        for frame in record_frames(records) {
            let Ok(frame) = frame else {
                return Subjects::Any;
            };
            match frame.id {
                play_clientbound::BUNDLE_DELIMITER => in_bundle = !in_bundle,
                play_clientbound::ADD_ENTITY => {
                    if !introduction.joins_frame(frame) {
                        return Subjects::Any;
                    }
                    only_players &= introduction.last_type() == Some(EntityType::Player as u32);
                }
                _ => introduces = introduces && introduction.joins_frame(frame),
            }
            if !only_players && !introduces {
                return Subjects::Any;
            }
        }
        if introduction.last_type().is_none() || in_bundle {
            Subjects::Any
        } else if only_players {
            Subjects::Players
        } else {
            Subjects::Introduced
        }
    }

    fn shares_records(&self, records: &[u8], subjects: Subjects) -> bool {
        let Self::Translated(_, session, _) = self else {
            return false;
        };
        record_packets(records).all(|packet| {
            let id = packet.ok().and_then(|packet| split_id(packet).ok());
            let scope = id.and_then(|frame| session.play_scope(frame.id, subjects));
            matches!(scope, Some(DownScope::Version | DownScope::Writer))
        })
    }

    fn shared_form(&self, id: i32) -> Option<SharedForm> {
        let Self::Translated(hop, session, _) = self else {
            return Some(SharedForm::Native);
        };
        if !session.shares_versions() {
            return None;
        }
        let protocol = hop.profile()?.protocol();
        if session.play_scope(id, Subjects::Any) == Some(DownScope::Version) {
            return Some(SharedForm::Packet { protocol });
        }
        if id != play_clientbound::LEVEL_CHUNK_WITH_LIGHT {
            return None;
        }
        let shared = &session.shared;
        Some(SharedForm::Chunk {
            protocol,
            hashed_seed: shared.settings.hashed_seed,
            level_min_y: shared.level_min_y?,
            level_height: shared.level_height?,
            biome_count: shared.registries.biome_count?,
        })
    }

    fn run_form(&self, run: &[u8], subjects: Subjects) -> Option<SharedForm> {
        if subjects != Subjects::Introduced {
            let first = record_packets(run).next()?.ok()?;
            return self.shared_form(split_id(first).ok()?.id);
        }
        let Self::Translated(_, session, _) = self else {
            return Some(SharedForm::Native);
        };
        if !session.table.shares_introductions {
            return None;
        }
        self.records_form()
    }

    #[inline]
    fn translates(form: &SharedForm) -> bool {
        *form != SharedForm::Native
    }

    fn release_spare(buffers: &mut TranslationBuffers, kept: impl Fn(usize) -> usize) {
        buffers.release_spare(kept);
    }

    fn clone_for_frames(&mut self) -> Self {
        let Self::Translated(hop, session, role) = self else {
            return Self::Native;
        };
        let entities = mem::take(&mut session.shared.entities);
        let copy = Self::Translated(*hop, session.clone(), *role);
        session.shared.entities = entities;
        copy
    }

    #[inline]
    fn tally(&self) -> Counters {
        self.counters().unwrap_or_default()
    }

    fn tally_since(&self, before: &Counters) -> Counters {
        self.tally().since(before)
    }

    fn add_tally(&mut self, change: &Counters) {
        let Self::Translated(_, session, role) = self else {
            return;
        };
        *role = Some(Role::Queue);
        session.shared.counters.add(*change);
    }

    fn set_tally(&mut self, tally: &Counters) {
        if let Self::Translated(_, session, _) = self {
            session.shared.counters = *tally;
        }
    }

    fn sends_inbound_facts(&self) -> bool {
        matches!(self, Self::Translated(..))
    }

    fn take_inbound_fact(&mut self) -> Option<ReaderFacts> {
        match self {
            Self::Native => None,
            Self::Translated(_, session, _) => session.shared.take_reader_facts(),
        }
    }

    fn take_outbound_fact(&mut self) -> Option<Bytes> {
        match self {
            Self::Native => None,
            Self::Translated(_, session, _) => session.shared.registries.writer.take(),
        }
    }

    fn apply_outbound_fact(&mut self, fact: Bytes) -> Result<(), TransformFault> {
        let Self::Translated(_, session, _) = self else {
            return Ok(());
        };
        let received = session.shared.registries.writer.receive_fact(fact);
        received.map_err(|error| TransformFault {
            id: -1,
            kind: error.into(),
        })
    }

    fn apply_inbound_fact(&mut self, facts: ReaderFacts) {
        if let Self::Translated(_, session, _) = self {
            session.shared.read_reader_facts(facts);
        }
    }

    #[inline]
    fn connection_packet<'a>(
        &'a mut self,
        state: ConnectionState,
        native: &'a [u8],
        buffers: &'a mut TranslationBuffers,
    ) -> &'a [u8] {
        match self {
            Self::Native => native,
            Self::Translated(_, session, _) => {
                chain::connection_packet(&mut buffers.rebuilt, session.table.steps(), state, native)
            }
        }
    }
}
