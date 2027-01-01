extern crate alloc;

mod nbt_bytes;
mod nbt_depth;
mod saved;
mod saved_bytes;

pub use saved::SlotStack;
pub use saved::read_saved;
pub use saved::read_saved_optional;
pub use saved::read_saved_patch;
pub use saved::read_saved_template;
pub use saved::read_saved_unpatched;
pub use saved::read_saved_with_slot;
pub use saved::read_slot;
pub use saved::write_saved;
pub use saved::write_saved_optional;
pub use saved::write_saved_with_slot;
pub use saved_bytes::read_saved_bytes;
