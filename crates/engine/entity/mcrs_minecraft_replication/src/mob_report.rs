use crate::attribute_state::AttributeState;
use crate::mob_signal::MobSignal;
use crate::reported_entry::ReportedEntry;
use crate::spawn_look::SpawnLook;
use glam::DVec3;
use mcrs_minecraft_debug_value::DebugChange;
use mcrs_minecraft_entity_kind::{ClientMotion, TrackingRange, TracksVelocity, UpdateInterval};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_item_stack_wire::WireStack;
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum MobReport {
    Spawn(MobSpawn),
    Move(MobState),
    Signal(MobSignal),
    Stack(WireStack),
    Entries(Vec<ReportedEntry>),
    Attribute(AttributeState),
    Debug(DebugChange),
}

#[derive(Clone, Debug, PartialEq)]
pub struct MobSpawn {
    pub entity_type: EntityType,
    pub tracking_range: TrackingRange,
    pub update_interval: UpdateInterval,
    pub tracks_velocity: TracksVelocity,
    pub client_motion: ClientMotion,
    pub living: bool,
    pub uuid: Uuid,
    pub state: MobState,
    pub look: SpawnLook,
    pub entries: Vec<ReportedEntry>,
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
    pub needs_sync: bool,
    pub health: f32,
    pub dying: bool,
}
