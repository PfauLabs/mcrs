use alloc::boxed::Box;
use alloc::vec::Vec;

use mcrs_minecraft_protocol::ConnectionState;
use mcrs_minecraft_protocol::bytes::{Bytes, BytesMut};
use mcrs_minecraft_protocol::frame::{FrameTransform, PacketFrame, TransformFault, Translated};
use mcrs_minecraft_protocol_translation_core::{Counters, FACT_RECORD, TranslateError, split_id};

use crate::chain;
use crate::hop::Hop;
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
    hop: Hop,
    session: &mut Session,
    packet: &[u8],
    records: &mut BytesMut,
    buffers: &mut TranslationBuffers,
) -> Result<Translated, TransformFault> {
    chain::down(hop.route(), session, packet, records, buffers)
        .map_err(|error| fault_of(packet, error))
}

fn fault_of(packet: &[u8], error: TranslateError) -> TransformFault {
    let id = split_id(packet).map_or(-1, |frame| frame.id);
    TransformFault {
        id,
        kind: error.into(),
    }
}

impl FrameTransform for Transform {
    type Buffers = TranslationBuffers;

    #[inline]
    fn capacity(buffers: &TranslationBuffers) -> usize {
        buffers.capacity()
    }

    #[inline]
    fn inbound(
        &mut self,
        frame: &PacketFrame,
        out: &mut Vec<PacketFrame>,
        buffers: &mut TranslationBuffers,
    ) -> Result<Translated, TransformFault> {
        match self {
            Self::Native => Ok(Translated::Unchanged),
            Self::Translated(hop, session, role) => {
                *role = Some(Role::Reader);
                chain::up(hop.route(), session, frame, out, buffers).map_err(|error| {
                    TransformFault {
                        id: frame.id,
                        kind: error.into(),
                    }
                })
            }
        }
    }

    #[inline]
    fn outbound(
        &mut self,
        packet: &[u8],
        records: &mut BytesMut,
        buffers: &mut TranslationBuffers,
    ) -> Result<Translated, TransformFault> {
        match self {
            Self::Native => Ok(Translated::Unchanged),
            Self::Translated(hop, session, role) => {
                *role = Some(Role::Queue);
                queued(*hop, session, packet, records, buffers)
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
            Self::Translated(hop, session, role) => {
                *role = Some(Role::Writer);
                chain::session_down(hop.route(), session, packet, records, buffers)
                    .map_err(|error| fault_of(packet, error))
            }
        }
    }

    #[inline]
    fn frames_unchanged(&self) -> bool {
        matches!(self, Self::Native)
    }

    fn take_inbound_fact(&mut self) -> Option<Bytes> {
        match self {
            Self::Native => None,
            Self::Translated(_, session, _) => match session.shared.take_reader_facts()? {
                Ok(fact) => Some(fact),
                Err(error) => {
                    tracing::warn!("the facts for the reader copy do not encode: {error:?}");
                    None
                }
            },
        }
    }

    fn apply_inbound_fact(&mut self, fact: &[u8]) -> Result<(), TransformFault> {
        match self {
            Self::Native => Ok(()),
            Self::Translated(_, session, _) => {
                session
                    .shared
                    .read_reader_facts(fact)
                    .map_err(|error| TransformFault {
                        id: FACT_RECORD,
                        kind: error.into(),
                    })
            }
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
                chain::connection_packet(&mut buffers.rebuilt, &session.hops, state, native)
            }
        }
    }
}
