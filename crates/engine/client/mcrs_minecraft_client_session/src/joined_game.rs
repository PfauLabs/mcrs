use bevy::prelude::*;
use mcrs_minecraft_dimension_key::registry_keys::{Dimension, DimensionType};
use mcrs_minecraft_protocol_field::player::PlayerSpawnInfo;
use mcrs_minecraft_resource::ResourceKeyBuf;
use mcrs_minecraft_resource_id::Id;

#[derive(Component, Clone, Debug)]
pub struct JoinedGame {
    pub player_id: i32,
    pub dimensions: Vec<ResourceKeyBuf<Dimension>>,
}

#[derive(Component, Clone, Debug)]
pub struct CurrentDimension {
    pub key: ResourceKeyBuf<Dimension>,
    pub dimension_type: Id<DimensionType>,
    pub is_flat: bool,
}

impl CurrentDimension {
    pub fn of(spawn: &PlayerSpawnInfo) -> Self {
        CurrentDimension {
            key: spawn.dimension.clone(),
            dimension_type: spawn.dimension_type_id,
            is_flat: spawn.is_flat,
        }
    }
}
