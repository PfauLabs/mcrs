use bevy_ecs::lifecycle::Add;
use bevy_ecs::observer::On;
use bevy_ecs::system::Commands;
use mcrs_minecraft_engine_entity_motion::Body;

use crate::PublishedTile;

pub(crate) fn start_unpublished(added: On<Add<Body>>, mut commands: Commands) {
    commands
        .entity(added.entity)
        .try_insert(PublishedTile::default());
}
