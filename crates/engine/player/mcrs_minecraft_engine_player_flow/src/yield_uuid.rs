use bevy_ecs::lifecycle::Add;
use bevy_ecs::observer::On;
use bevy_ecs::query::Without;
use bevy_ecs::system::{Commands, Query, Res};
use mcrs_minecraft_engine_dimension::EntityIndex;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_entity_key::EntityUuid;

pub(crate) fn yield_uuid(
    added: On<Add<Player>>,
    players: Query<&EntityUuid>,
    others: Query<(), Without<Player>>,
    index: Res<EntityIndex>,
    mut commands: Commands,
) {
    let Ok(&uuid) = players.get(added.entity) else {
        return;
    };
    if let Some(holder) = index.get(uuid)
        && others.contains(holder)
    {
        commands.entity(holder).despawn();
    }
}
