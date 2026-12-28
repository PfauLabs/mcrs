#![recursion_limit = "2048"]

mod data_pack;
mod dimension_assets_plugin;
mod dimension_worlds_plugin;
mod engine_plugin;
mod require;
pub mod runner;
mod server_core_plugin;
mod server_network_plugin;
mod server_thread;
mod services_key_fetch;
mod world_folder;
pub mod world_options;

pub use data_pack::{DataPack, DataPackError};
pub use dimension_assets_plugin::DimensionAssetsPlugin;
pub use dimension_worlds_plugin::DimensionWorldsPlugin;
pub use engine_plugin::EnginePlugin;
pub use mcrs_minecraft_engine_connection::BoundAddress;
pub use mcrs_minecraft_engine_connection::InboundRateLimit;
pub use mcrs_minecraft_engine_world::spawn_server_thread;
pub use mcrs_minecraft_region_file::RecordCompression;
pub use runner::{
    DEFAULT_TPS, drain_dim_despawn_queue, drain_dim_spawn_queue, run_server_loop,
    run_server_loop_with, take_dim_outputs,
};
pub use server_core_plugin::ServerCorePlugin;
pub use server_network_plugin::ServerNetworkPlugin;
pub use server_thread::{ServerThread, ServerThreadError};
pub use world_folder::WorldFolder;
