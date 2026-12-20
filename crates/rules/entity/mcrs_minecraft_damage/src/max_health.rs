use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_entity_attribute::AttributeInstances;

#[must_use]
pub fn max_health(instances: &AttributeInstances) -> f32 {
    (instances.value(Attribute::MaxHealth).unwrap_or_default() as f32).max(0.0)
}
