use bevy_ecs::resource::Resource;
use bevy_ecs::schedule::SystemSet;
use mcrs_minecraft_dimension_key::registry_keys::Dimension;
use mcrs_minecraft_resource::ResourceKeyBuf;
use mcrs_minecraft_save::Autosave;
use mcrs_minecraft_world_preset::DimensionRecipe;

use crate::dimension_template::DimensionStorage;

#[derive(Debug, Clone)]
pub struct DimSpawnRequest {
    pub dimension: ResourceKeyBuf<Dimension>,
    pub recipe: DimensionRecipe,
    pub storage: DimensionStorage,
    pub autosave: Autosave,
    pub mode: DimSpawnMode,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DimSpawnMode {
    Background,
    BeforeNextTick,
}

#[derive(Resource, Default)]
pub struct DimSpawnQueue(pub Vec<DimSpawnRequest>);

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DimSpawnEnqueue;
