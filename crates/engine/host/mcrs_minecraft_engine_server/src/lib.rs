#![recursion_limit = "2048"]

mod between_ticks;
mod data_pack;
mod dimension_worlds_plugin;
mod engine_plugin;
mod require;
pub mod runner;
mod server_core_plugin;
mod server_network_plugin;
mod server_thread;
mod world_open_error;
pub mod world_options;

pub use between_ticks::{drain_dim_despawn_queue, drain_dim_spawn_queue, take_dim_outputs};
pub use data_pack::{DataPack, DataPackError};
pub use dimension_worlds_plugin::DimensionWorldsPlugin;
pub use engine_plugin::EnginePlugin;
pub use mcrs_engine_link::Placement;
#[cfg(feature = "client-jar")]
pub use mcrs_minecraft_client_jar::ClientJar;
pub use mcrs_minecraft_engine_world::WorldCells;
pub use mcrs_minecraft_engine_world::spawn_server_thread;
pub use mcrs_minecraft_game_mode::GameMode;
pub use mcrs_minecraft_network::inbound_rate::InboundRateLimit;
pub use mcrs_minecraft_network::{BoundAddress, EmptyForwardingSecret, ForwardingSecret};
pub use mcrs_minecraft_region_disk::{RecordCompression, SynchronousWrites};
pub use runner::{DEFAULT_TPS, run_server_loop, run_server_loop_with};
pub use server_core_plugin::ServerCorePlugin;
pub use server_network_plugin::ServerNetworkPlugin;
pub use server_thread::{ServerThread, ServerThreadError};
pub use world_open_error::WorldOpenError;
