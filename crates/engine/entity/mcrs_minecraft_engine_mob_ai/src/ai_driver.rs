use bevy_ecs::resource::Resource;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;

#[derive(Resource, Debug)]
pub struct AiDriver<A: Send + Sync + 'static> {
    ai_for: fn(EntityType) -> Option<A>,
}

impl<A: Send + Sync + 'static> AiDriver<A> {
    #[must_use]
    pub const fn new(ai_for: fn(EntityType) -> Option<A>) -> Self {
        Self { ai_for }
    }

    pub(crate) fn ai_for(&self, entity_type: EntityType) -> Option<A> {
        (self.ai_for)(entity_type)
    }
}
