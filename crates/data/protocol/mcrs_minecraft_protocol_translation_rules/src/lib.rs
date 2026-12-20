#![no_std]

extern crate alloc;

mod block_rule;
mod hashed;
mod key_substitute;
mod object_content;
mod saved_entry;
mod section;
mod tag_join;

pub use block_rule::BlockRule;
pub use block_rule::FixedProperty;
pub use block_rule::MappedProperty;
pub use block_rule::MappedValue;
pub use block_rule::apply_block_rules;
pub use block_rule::apply_rule;
pub use block_rule::child_mut;
pub use hashed::MAX_HASHED_ENTRIES;
pub use hashed::entry_count;
pub use hashed::hashed_extent;
pub use hashed::map_claim_with;
pub use key_substitute::AtlasSubstitute;
pub use key_substitute::ComponentDefaults;
pub use key_substitute::DefaultItems;
pub use key_substitute::FilterMask;
pub use key_substitute::HoverItem;
pub use key_substitute::Hovers;
pub use key_substitute::KeySubstitute;
pub use key_substitute::TextPacket;
pub use key_substitute::any_uuid;
pub use key_substitute::direct_sound;
pub use object_content::ObjectContent;
pub use object_content::literal_object;
pub use saved_entry::EntryChange;
pub use saved_entry::full_key;
pub use saved_entry::substitute_entry;
pub use section::SECTION_COUNTS_BYTES;
pub use section::copy_biomes;
pub use section::map_block_states;
pub use section::map_section_updates;
pub use tag_join::Fluids;
pub use tag_join::TagJoin;
