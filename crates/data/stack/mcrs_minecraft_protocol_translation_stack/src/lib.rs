#![no_std]

extern crate alloc;

mod default_patch;
mod item_packets;
mod slot_display;
mod splice;
mod stack_rules;

pub use default_patch::DefaultPatch;
pub use default_patch::DefaultValue;
pub use default_patch::RemovedDefault;
pub use default_patch::RemovedItems;
pub use item_packets::advancements;
pub use item_packets::container_content;
pub use item_packets::equipment;
pub use item_packets::merchant_offers;
pub use item_packets::recipe_book_add;
pub use item_packets::recipe_display;
pub use item_packets::recipes;
pub use slot_display::slot_display;
pub use slot_display::slot_display_774;
pub use splice::StackForm;
pub use splice::StackSplice;
pub use splice::Stacks;
pub use splice::splice_required;
pub use splice::splice_stack;
pub use stack_rules::AdvancementPosition;
pub use stack_rules::RequiredWalk;
pub use stack_rules::SlotDisplayWalk;
pub use stack_rules::StackRules;
pub use stack_rules::StackWalk;
pub use stack_rules::TagForm;
pub use stack_rules::TextWalk;
