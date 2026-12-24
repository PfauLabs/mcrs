#![no_std]

extern crate alloc;

mod creative_slot_lock;
mod damage;
mod item_stack;
mod item_template;
mod max_damage;
mod max_stack_size;
mod opaque_component;
mod patch;
mod patch_entry;
mod prototype;
mod prototypes;
mod saved_error;
mod unbreakable;
mod undecoded_wire_value;

pub use creative_slot_lock::CreativeSlotLock;
pub use damage::Damage;
pub use item_stack::ItemStack;
pub use item_template::Count;
pub use item_template::ItemTemplate;
pub use item_template::Kind;
pub use max_damage::MaxDamage;
pub use max_stack_size::MaxStackSize;
pub use opaque_component::OpaqueComponent;
pub use patch::Patch;
pub use patch_entry::PatchEntry;
pub use patch_entry::UndecodedValue;
pub use prototype::Prototype;
pub use prototypes::Prototypes;
pub use saved_error::SavedError;
pub use unbreakable::Unbreakable;
pub use undecoded_wire_value::UndecodedWireValue;
