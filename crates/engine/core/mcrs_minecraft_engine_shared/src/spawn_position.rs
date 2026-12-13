use bevy_ecs::resource::Resource;
use bevy_math::DVec3;
use mcrs_minecraft_save::RespawnData;

#[derive(Resource, Debug, Clone)]
pub struct SavedSpawn(pub RespawnData);

#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct SpawnOverride(pub DVec3);
