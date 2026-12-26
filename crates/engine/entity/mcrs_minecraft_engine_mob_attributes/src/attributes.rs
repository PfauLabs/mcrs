use bevy_ecs::component::Component;
use bevy_ecs::system::EntityCommands;
use mcrs_minecraft_entity_attribute::AttributeInstances;

#[derive(Component, Debug, PartialEq)]
pub struct Attributes {
    pub(crate) instances: AttributeInstances,
}

impl Attributes {
    #[must_use]
    pub const fn new(instances: AttributeInstances) -> Self {
        Self { instances }
    }

    #[must_use]
    pub const fn instances(&self) -> &AttributeInstances {
        &self.instances
    }
}

pub fn spawn_attributes(mut entity: EntityCommands, instances: AttributeInstances) {
    entity.insert(Attributes::new(instances));
}
