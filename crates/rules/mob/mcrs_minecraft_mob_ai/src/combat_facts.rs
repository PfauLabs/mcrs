use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_core::Difficulty;
use mcrs_minecraft_damage::HurtBy;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;

use crate::Anger;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CombatFacts {
    pub kind: EntityType,
    pub bounds: Aabb,
    pub follow_range: f64,
    pub difficulty: Difficulty,
    pub attack_target: Option<EntityUuid>,
    pub hurt_by: Option<HurtBy>,
    pub anger: Option<Anger>,
}
