use mcrs_minecraft_entity_key::EntityId;
use mcrs_minecraft_protocol::VarInt;

#[must_use]
pub fn wire_id(subject: EntityId) -> VarInt {
    VarInt(subject.0.cast_signed())
}
