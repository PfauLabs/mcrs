use bevy_ecs::component::Component;
use mcrs_minecraft_engine_shared::RowSight;
use mcrs_minecraft_entity_key::{EntityId, TileKey};

#[derive(Component, Clone, Debug, PartialEq, Eq)]
#[component(storage = "SparseSet")]
pub struct Replicated {
    pub id: EntityId,
    pub tile: TileKey,
    pub visibility: Visibility,
    pub sight: RowSight,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Visibility {
    Shown,
    Hidden,
}
