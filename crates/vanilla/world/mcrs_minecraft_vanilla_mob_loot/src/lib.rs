#![no_std]

extern crate alloc;

mod death_loot_table;
mod drop_mob_loot;
mod mob_death_drops;
mod mob_loot_plugin;
mod mob_loot_world;

pub use death_loot_table::DeathLootTable;
pub use mob_death_drops::MobDeathDrops;
pub use mob_loot_plugin::MobLootPlugin;
