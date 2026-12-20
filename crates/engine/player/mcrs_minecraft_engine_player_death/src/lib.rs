#![no_std]

extern crate alloc;

mod death_message;
mod hide_dead_players;
mod player_death_plugin;
mod player_death_set;
mod respawn_players;
mod send_health;
mod send_kill;
mod signal_hits;
mod unload_dead_players;

pub use death_message::DeathMessage;
pub use player_death_plugin::PlayerDeathPlugin;
pub use player_death_set::PlayerDeathSet;
