#![no_std]

extern crate alloc;

mod close_menu_sync;
mod inventory_sync_plugin;
mod menu_content;
mod open_menu_sync;
mod send_full_state;
mod slot_stack;
mod sync_held_slot;
mod sync_menus;
mod wire_names;

pub use inventory_sync_plugin::{InventoryServerSet, InventorySyncPlugin};
