#![no_std]

extern crate alloc;

mod first_spawn;
#[cfg(test)]
mod first_spawn_tests;
mod pending_spawn_search;
mod prepare_joins;
mod request_respawns;
mod respawn_command;
mod respawn_plugin;
mod spawn_blocks;
#[cfg(test)]
mod spawn_blocks_tests;
mod spawn_residency;
mod spawn_site;
mod vanilla_respawn_plugin;

pub use spawn_residency::SpawnResidency;
pub use vanilla_respawn_plugin::VanillaRespawnPlugin;
