use bevy_ecs::entity::Entity;
use bevy_ecs::resource::Resource;

#[derive(Resource, Default)]
pub(crate) struct Diggers(pub(crate) Vec<Entity>);

impl Diggers {
    pub(crate) fn add(&mut self, player: Entity) {
        if !self.0.contains(&player) {
            self.0.push(player);
        }
    }
}
