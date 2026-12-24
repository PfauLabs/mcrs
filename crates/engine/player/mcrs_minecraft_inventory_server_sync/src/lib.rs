#![no_std]

extern crate alloc;

mod apply_view_change;
mod close_menu_sync;
mod inventory_sync_plugin;
mod menu_content;
mod menu_sync;
mod open_menu_sync;
mod send_full_state;
mod sent_selected;
mod slot_stack;
mod sync_held_slot;
mod sync_menus;
mod sync_work;
mod unshown_entries;
mod wear_inventory;
mod wire_names;

pub use inventory_sync_plugin::{InventoryServerSet, InventorySyncPlugin};
pub use menu_sync::MenuSync;
pub use wear_inventory::InventoryEquipmentPlugin;
