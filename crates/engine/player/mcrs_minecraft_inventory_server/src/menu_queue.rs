use bevy_ecs::entity::Entity;
use bevy_ecs::resource::Resource;

#[derive(Resource, Debug, Default)]
pub struct MenuQueue {
    pub content: Vec<Entity>,
}

impl MenuQueue {
    pub fn settle(&mut self) {
        self.content.sort_unstable();
        self.content.dedup();
    }
}
