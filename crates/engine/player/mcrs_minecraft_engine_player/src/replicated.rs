use bevy_ecs::component::Component;
use mcrs_minecraft_entity_key::{EntityId, TileKey};
use mcrs_minecraft_replication::Listing;

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Replicated {
    pub id: EntityId,
    pub tile: TileKey,
    pub visibility: Visibility,
    pub listing: Listing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Visibility {
    Shown,
    Hidden,
}
