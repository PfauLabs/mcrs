use alloc::boxed::Box;
use alloc::vec::Vec;

use mcrs_minecraft_protocol::bytes::{Bytes, BytesMut};
use mcrs_minecraft_protocol::frame::{
    CloseClass, FrameTransform, PacketFrame, TransformFault, Translated,
};
use mcrs_minecraft_protocol::{ConnectionState, Decode, VarInt};
use mcrs_minecraft_protocol_translation_core::{
    Counters, FACT_RECORD, SessionState, TranslateError,
};

use crate::chain;
use crate::hop::Hop;

#[derive(Clone, Debug, Default)]
pub enum Transform {
    #[default]
    Native,
    Translated(Hop, Box<SessionState>),
}

impl Transform {
    #[must_use]
    pub fn counters(&self) -> Option<Counters> {
        match self {
            Self::Native => None,
            Self::Translated(_, session) => Some(session.counters),
        }
    }
}

impl Drop for Transform {
    fn drop(&mut self) {
        let Self::Translated(hop, session) = self else {
            return;
        };
        let Counters {
            translated,
            dropped,
            degraded,
            pruned,
            emulated,
            entity_cap_reached,
            resynced,
        } = session.counters;
        if translated | dropped | degraded | pruned | emulated | entity_cap_reached | resynced != 0
        {
            tracing::info!(
                hop = ?hop,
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
}

fn fault_of(packet: &[u8], error: TranslateError) -> TransformFault {
    let mut body = packet;
    let id = VarInt::decode(&mut body).map_or(-1, |id| id.0);
    TransformFault {
        id,
        kind: error.into(),
    }
}

impl FrameTransform for Transform {
    #[inline]
    fn inbound(
        &mut self,
        frame: &PacketFrame,
        out: &mut Vec<PacketFrame>,
    ) -> Result<Translated, TransformFault> {
        match self {
            Self::Native => Ok(Translated::Unchanged),
            Self::Translated(hop, session) => {
                chain::up(hop.route(), session, frame, out).map_err(|error| TransformFault {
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
        records: &mut BytesMut,
    ) -> Result<Translated, TransformFault> {
        match self {
            Self::Native => Ok(Translated::Unchanged),
            Self::Translated(hop, session) => chain::down(hop.route(), session, packet, records)
                .map_err(|error| fault_of(packet, error)),
        }
    }

    #[inline]
    fn frame(
        &mut self,
        packet: &[u8],
        records: &mut BytesMut,
    ) -> Result<Translated, TransformFault> {
        match self {
            Self::Native => Ok(Translated::Unchanged),
            Self::Translated(hop, session) => {
                { chain::session_down(hop.route(), session, packet, records) }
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
            Self::Translated(_, session) => match session.reader_facts.take()? {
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
            Self::Translated(_, session) => {
                session
                    .reader_facts
                    .read(fact)
                    .map_err(|error| TransformFault {
                        id: FACT_RECORD,
                        kind: error.into(),
                    })
            }
        }
    }

    #[inline]
    fn disconnect<'a>(
        &'a mut self,
        state: ConnectionState,
        _class: CloseClass,
        native: &'a [u8],
    ) -> &'a [u8] {
        match self {
            Self::Native => native,
            Self::Translated(_, session) => chain::disconnect(session, state, native),
        }
    }
}
