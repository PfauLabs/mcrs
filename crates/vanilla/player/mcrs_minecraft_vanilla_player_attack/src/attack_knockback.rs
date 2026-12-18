use bevy_ecs::{change_detection::Tick, entity::Entity, resource::Resource, system::Res};
use glam::DVec3;
use mcrs_minecraft_entity_key::EntityUuid;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct AttackKnockback {
    pub(crate) attacker: Entity,
    pub(crate) attacker_uuid: EntityUuid,
    pub(crate) target: Entity,
    pub(crate) strength: f32,
    pub(crate) yaw: f32,
    pub(crate) position: DVec3,
    pub(crate) sprint_changed: Tick,
    pub(crate) critical: bool,
    pub(crate) sweep: bool,
    pub(crate) target_midpoint: DVec3,
    pub(crate) attacker_height: f64,
}

#[derive(Resource, Clone, Debug, Default)]
pub(crate) struct AttackKnockbacks(pub(crate) Vec<AttackKnockback>);

pub(crate) fn has_attack_knockbacks(knockbacks: Res<AttackKnockbacks>) -> bool {
    !knockbacks.0.is_empty()
}
