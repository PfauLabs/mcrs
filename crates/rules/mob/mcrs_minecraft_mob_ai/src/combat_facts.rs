use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_core::Difficulty;
use mcrs_minecraft_damage::HurtBy;
use mcrs_minecraft_entity_key::EntityUuid;

use crate::AngryAt;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CombatFacts {
    pub bounds: Aabb,
    pub follow_range: f64,
    pub difficulty: Difficulty,
    pub attack_target: Option<EntityUuid>,
    pub hurt_by: Option<HurtBy>,
    pub angry_at: AngryAt,
    pub universal_anger: bool,
}
