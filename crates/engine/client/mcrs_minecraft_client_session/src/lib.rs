#[cfg(not(target_family = "wasm"))]
mod asset_source;
mod collision_tables;
mod custom_payload;
mod entity_data;
mod entity_form_data;
mod game_packets;
mod hud_visibility;
mod joined_game;
mod player;
mod player_view;
mod pong;
mod receive_error;
mod received;
mod registries;
mod session;

#[cfg(not(target_family = "wasm"))]
pub use asset_source::asset_source;
pub use collision_tables::ClientPhysicsTables;
pub use custom_payload::{CustomPayload, CustomPayloadAppExt, CustomPayloadChannel};
pub use entity_data::{AcceptedEntityData, EntityDataPlugin, initial_entity_data};
pub use entity_form_data::insert_entity_form;
pub use game_packets::GAME_CLIENTBOUND;
pub use hud_visibility::{HudVisibility, hud_hidden};
pub use joined_game::{CurrentDimension, JoinSettings, JoinedGame, JoinedGamePlugin};
pub use player::{LocalPlayer, LocalPlayerSpawned, PlayerSpawn, look_direction};
pub use player_view::{
    ChunkCacheCenter, ChunkCacheRadius, PlayerViewPlugin, RequestedViewDistance,
};
pub use receive_error::ReceiveError;
pub use registries::{
    ClientRegistriesPlugin, LastConfiguration, LocalCorpus, SessionSet, load_registries,
};
pub use session::{
    InSession, LevelChunksLoad, SessionEntities, entered_configuration, session_boundary,
};
