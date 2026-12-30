use bevy_ecs::component::Component;
use bevy_ecs::system::EntityCommands;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_entity_attribute::AttributeInstances;

#[derive(Component, Debug, PartialEq)]
pub struct Attributes {
    pub(crate) instances: AttributeInstances,
}

impl Attributes {
    pub(crate) const fn new(instances: AttributeInstances) -> Self {
        Self { instances }
    }

    #[must_use]
    pub const fn instances(&self) -> &AttributeInstances {
        &self.instances
    }
}

#[must_use]
pub fn attribute_value(attributes: Option<&Attributes>, attribute: Attribute) -> f64 {
    attributes.map_or(attribute.definition().default, |attributes| {
        attributes.instances().value_or_default(attribute)
    })
}

pub fn spawn_attributes(mut entity: EntityCommands, instances: AttributeInstances) {
    entity.insert(Attributes::new(instances));
}
