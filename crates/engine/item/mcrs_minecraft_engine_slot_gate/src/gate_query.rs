use bevy_ecs::entity::Entity;
use mcrs_minecraft_engine_slots::SlotRef;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct GateQuery {
    pub slot: SlotRef,
    pub actor: Entity,
    pub stack: Entity,
}
