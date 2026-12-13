use crate::attribute_state::AttributeState;
use crate::mob_signal::MobSignal;
use crate::spawn_look::SpawnLook;
use glam::DVec3;
use mcrs_minecraft_entity::EntityTypeData;
use mcrs_minecraft_item_stack_wire::WireStack;
use mcrs_minecraft_protocol_field::entity::MetadataEntry;
use uuid::Uuid;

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

#[derive(Clone, Debug, PartialEq)]
pub struct MobSpawn {
    pub kind: &'static EntityTypeData,
    pub uuid: Uuid,
    pub state: MobState,
    pub look: SpawnLook,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MobState {
    pub position: DVec3,
    pub velocity: DVec3,
    pub yaw: f32,
    pub pitch: f32,
    pub head_yaw: f32,
    pub on_ground: bool,
    pub horizontal_collision: bool,
    pub vertical_collision: bool,
    pub bounced: bool,
    pub health: f32,
    pub dying: bool,
}
