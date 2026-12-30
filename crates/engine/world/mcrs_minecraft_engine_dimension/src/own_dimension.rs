use bevy_ecs::prelude::With;
use bevy_ecs::world::World;
use mcrs_minecraft_dimension_key::registry_keys::Dimension as DimensionKey;
use mcrs_minecraft_resource::ResourceKeyBuf;

use crate::dimension::Dimension;

#[must_use]
pub fn own_dimension_key(world: &World) -> Option<&ResourceKeyBuf<DimensionKey>> {
    world
        .try_query_filtered::<&ResourceKeyBuf<DimensionKey>, With<Dimension>>()?
        .single(world)
        .ok()
}
