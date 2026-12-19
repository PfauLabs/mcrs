use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;

#[must_use]
pub fn max_health(attributes: Option<&Attributes>) -> f32 {
    let max_health = attributes.map_or_else(
        || {
            mcrs_minecraft_entity::attribute_bases(EntityType::Player)
                .and_then(|bases| bases.base(Attribute::MaxHealth))
        },
        |attributes| attributes.instances().value(Attribute::MaxHealth),
    );
    (max_health.unwrap_or_default() as f32).max(0.0)
}
