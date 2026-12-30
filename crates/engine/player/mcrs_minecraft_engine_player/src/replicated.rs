use bevy_ecs::component::Component;
use glam::DVec3;
use mcrs_minecraft_engine_shared::RowSight;
use mcrs_minecraft_entity_key::{EntityId, TileKey};

#[derive(Component, Clone, Debug, PartialEq)]
#[component(storage = "SparseSet")]
pub struct Replicated {
    pub id: EntityId,
    pub tile: TileKey,
    pub visibility: Visibility,
    pub sight: RowSight,
    pub position: DVec3,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Visibility {
    Shown,
    Hidden,
}
