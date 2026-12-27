use mcrs_minecraft_core::Difficulty;
use mcrs_minecraft_damage::HurtBy;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;

use crate::Anger;

#[derive(Debug)]
pub struct Combat<'a, C: ?Sized> {
    pub candidates: &'a C,
    pub kind: EntityType,
    pub follow_range: f64,
    pub difficulty: Difficulty,
    pub attack_target: Option<EntityUuid>,
    pub hurt_by: Option<HurtBy>,
    pub anger: Option<Anger>,
}
