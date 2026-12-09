use bevy_ecs::system::EntityCommands;
use bevy_ecs::world::EntityWorldMut;
use mcrs_minecraft_engine_item_request::Request;

use crate::commit::commit;

pub trait RequestCommandsExt {
    fn request(&mut self, request: Request) -> &mut Self;
}

impl RequestCommandsExt for EntityCommands<'_> {
    fn request(&mut self, request: Request) -> &mut Self {
        self.queue_silenced(move |entity: EntityWorldMut| {
            let holder = entity.id();
            commit(entity.into_world_mut(), holder, request);
        })
    }
}
