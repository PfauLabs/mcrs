use mcrs_minecraft_protocol::{ConnectionState, Packet, PacketSide};
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundSetEntityData;
use mcrs_minecraft_protocol_field::entity::METADATA_END;
use mcrs_minecraft_wire::Sink;
use mcrs_minecraft_wire::{Encode, Result, VarInt};

use crate::entry_bytes::EntryBytes;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EntityDataRecord<'a> {
    entity_id: VarInt,
    entries: &'a EntryBytes,
}

impl<'a> EntityDataRecord<'a> {
    #[must_use]
    pub fn of(entity_id: VarInt, entries: &'a EntryBytes) -> Option<Self> {
        (!entries.as_bytes().is_empty()).then_some(Self { entity_id, entries })
    }
}

impl Packet for EntityDataRecord<'_> {
    const ID: i32 = ClientboundSetEntityData::ID;
    const NAME: &'static str = ClientboundSetEntityData::NAME;
    const SIDE: PacketSide = ClientboundSetEntityData::SIDE;
    const STATE: ConnectionState = ClientboundSetEntityData::STATE;
}

impl Encode for EntityDataRecord<'_> {
    fn encode(&self, out: &mut impl Sink) -> Result<()> {
        self.entity_id.encode(out)?;
        out.put(self.entries.as_bytes());
        METADATA_END.encode(out)
    }
}
