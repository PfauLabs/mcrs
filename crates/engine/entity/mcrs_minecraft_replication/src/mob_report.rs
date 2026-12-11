use crate::attribute_state::AttributeState;
use crate::mob_signal::MobSignal;
use crate::mob_spawn::MobSpawn;
use crate::mob_state::MobState;
use mcrs_minecraft_item_stack_wire::WireStack;
use mcrs_minecraft_protocol_field::entity::MetadataEntry;

#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum MobReport {
    Spawn(MobSpawn),
    Move(MobState),
    Signal(MobSignal),
    Stack(WireStack),
    Entries(Vec<MetadataEntry<'static>>),
    Attribute(AttributeState),
}
