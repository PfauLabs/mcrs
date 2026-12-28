use bevy_ecs::prelude::With;
use bevy_ecs::world::World;
use mcrs_minecraft_dimension_key::registry_keys::Dimension as DimensionKey;
use mcrs_minecraft_engine_dimension::Dimension;
use mcrs_minecraft_resource::ResourceKeyBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum DimensionChangeError {
    #[error("no other running dimension is the one the player changes to")]
    NoDimension,
    #[error("the old world holds no such player")]
    NoPlayer,
    #[error("the player lacks the state its arrival sends")]
    NoArrivalState,
    #[error("the world does not take hits")]
    NoHitQueue,
    #[error("the world does not take swings")]
    NoSwings,
    #[error("an observer cancelled the teleport")]
    Cancelled,
    #[error("the destination is outside the world")]
    OutOfWorld,
    #[error("the destination states a number that is not finite")]
    NotFinite,
}

#[must_use]
pub fn is_own_dimension(world: &World, to: &ResourceKeyBuf<DimensionKey>) -> bool {
    world
        .try_query_filtered::<&ResourceKeyBuf<DimensionKey>, With<Dimension>>()
        .and_then(|mut own| own.single(world).ok().map(|own| own == to))
        .unwrap_or(false)
}
