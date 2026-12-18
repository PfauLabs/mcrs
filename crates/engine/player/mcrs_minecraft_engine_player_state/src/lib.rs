#![no_std]

extern crate alloc;

mod client_info;
mod client_on_ground;
mod game_mode;
mod loaded_client;
mod network_id;
mod own_attributes_set;
mod player_dimensions;
mod player_sprinting;
mod player_state;
mod respawn_packet;
mod saved_transform;
mod shift_key;
mod teleport;

pub use client_info::{ClientInfo, ClientInfoPlugin};
pub use client_on_ground::ClientOnGround;
pub use game_mode::{GameModePlugin, GameModeSendSet, ListedGameMode, abilities};
pub use loaded_client::{LoadedClientPlugin, LoadedClientTickSet, UnloadedClient};
pub use network_id::player_network_id;
pub use own_attributes_set::OwnAttributesSet;
pub use player_dimensions::{PlayerBody, PlayerBodyItem, player_dimensions, player_scale};
pub use player_sprinting::{PlayerSprinting, PlayerSprintingPlugin, PlayerSwimming};
pub use player_state::{
    Effect, Ints, PlayerFileState, player_state_keys, xp_needed_for_next_level,
};
pub use respawn_packet::{KeptPlayerData, respawn_packet};
pub use saved_transform::SavedTransform;
pub use shift_key::{ShiftKey, ShiftKeyPlugin};
pub use teleport::{
    AcceptOutcome, MAX_XZ, MAX_XZ_BLOCKS, MAX_Y, TeleportState, landing, position_packet,
    teleport_to, within_world_bounds,
};
