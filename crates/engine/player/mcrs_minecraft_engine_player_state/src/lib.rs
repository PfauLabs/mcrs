#![no_std]

extern crate alloc;

mod client_info;
mod game_mode;
mod level_info;
mod loaded_client;
mod movement;
mod network_id;
mod own_attributes_set;
mod player_dimensions;
mod player_request;
mod player_sprinting;
mod player_state;
mod respawn_packet;
mod saved_transform;
mod shift_key;
mod teleport;

pub use client_info::{
    AppearanceEntriesPlugin, ClientChatMode, ClientInfo, ClientInfoPlugin, ClientLocale,
    ClientViewDistance, PlayerAppearance,
};
pub use game_mode::{
    ChangeGameMode, GameModeChanged, GameModePlugin, GameModeSendSet, ListedGameMode, SentAbilities,
};
pub use level_info::{LevelInfo, LevelState, level_info_packets};
pub use loaded_client::{LoadedClientPlugin, UnloadedClient};
pub use movement::{AcceptedPath, FallDistancePlugin, LastMove, LastMovePlugin, MovementPlugin};
pub use network_id::player_network_id;
pub use own_attributes_set::OwnAttributesSet;
pub use player_dimensions::{PlayerShape, PlayerShapeItem, player_dimensions, player_scale};
pub use player_request::{
    EnterLevel, EntityTeleportChange, EntityTeleportRequest, PlayerMotionSet, PlayerRequest,
    TeleportBodyYaw, TeleportRefusal, TeleportVelocity,
};
pub use player_sprinting::PlayerSprintingPlugin;
pub use player_state::{
    CarriedFileState, Ints, PlayerFileState, PlayerFood, PortalCooldown, state_keys,
};
pub use respawn_packet::respawn_packet;
pub use saved_transform::{NanPos, SavedTransform};
pub use shift_key::ShiftKeyPlugin;
pub use teleport::{
    AcceptOutcome, Arrival, ArrivalSpot, ClientLevel, DepartureRequest, DepartureRequests,
    EntityTeleported, MAX_XZ, MAX_XZ_BLOCKS, MAX_Y, Place, TeleportSync, landing, teleport_to,
    within_world_bounds,
};
