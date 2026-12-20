use bevy_ecs::resource::Resource;
use mcrs_minecraft_entity::EntityTypeData;

#[derive(Resource, Debug)]
pub struct AiDriver<A: Send + Sync + 'static> {
    ai_for: fn(&'static EntityTypeData) -> Option<A>,
}

impl<A: Send + Sync + 'static> AiDriver<A> {
    #[must_use]
    pub const fn new(ai_for: fn(&'static EntityTypeData) -> Option<A>) -> Self {
        Self { ai_for }
    }

    pub(crate) fn ai_for(&self, kind: &'static EntityTypeData) -> Option<A> {
        (self.ai_for)(kind)
    }
}
