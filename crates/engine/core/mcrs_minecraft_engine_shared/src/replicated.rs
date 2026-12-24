use bevy_ecs::component::Component;
use mcrs_minecraft_entity_key::{EntityId, TileKey};
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_replication::Listing;
use serde::{Deserialize, Serialize};

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Replicated {
    pub id: EntityId,
    pub tile: TileKey,
    pub game_mode: GameMode,
    pub visibility: Visibility,
    pub listing: Listing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Visibility {
    Shown,
    Hidden,
}

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[component(storage = "SparseSet")]
pub struct HiddenPlayer;

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[component(storage = "SparseSet")]
pub struct UnlistedPlayer;
