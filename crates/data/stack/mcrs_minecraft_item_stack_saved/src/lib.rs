extern crate alloc;

mod nbt_bytes;
mod nbt_depth;
mod saved;
mod saved_bytes;
mod saved_key;
mod slot_stack;
mod tag_number;

pub use nbt_depth::check_nbt_depth;
pub use saved::read_saved;
pub use saved::read_saved_optional;
pub use saved::read_saved_patch;
pub use saved::read_saved_template;
pub use saved::read_saved_with_slot;
pub use saved::write_saved;
pub use saved::write_saved_optional;
pub use saved::write_saved_with_slot;
pub use saved_bytes::read_saved_bytes;
pub use slot_stack::SlotStack;
