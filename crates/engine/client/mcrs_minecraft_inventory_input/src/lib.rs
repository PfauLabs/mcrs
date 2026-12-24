#![no_std]

extern crate alloc;

mod hand_input;
mod inventory_client_set;
mod menu_input;

pub use hand_input::HandInput;
pub use inventory_client_set::InventoryClientSet;
pub use menu_input::CreativeArea;
pub use menu_input::CreativeClick;
pub use menu_input::GridSlotAccess;
pub use menu_input::HotbarSlotWrite;
pub use menu_input::MenuAction;
pub use menu_input::MenuInput;
