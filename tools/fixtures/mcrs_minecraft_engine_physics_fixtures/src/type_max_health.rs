use mcrs_minecraft_damage::max_health;
use mcrs_minecraft_entity_attribute::AttributeInstances;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;

#[must_use]
pub fn type_max_health(entity_type: EntityType) -> f32 {
    mcrs_minecraft_entity::attribute_bases(entity_type)
        .map_or(0.0, |bases| max_health(&AttributeInstances::new(bases)))
}
