use glam::DVec3;
use mcrs_minecraft_entity_data_key::registry_keys::DamageType;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_resource_id::Id;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EnchantedHit {
    pub victim: EntityType,
    pub victim_position: DVec3,
    pub damage_type: Id<DamageType>,
    pub attacker: Option<EntityType>,
    pub direct_attacker: Option<EntityType>,
    pub is_direct: bool,
}
