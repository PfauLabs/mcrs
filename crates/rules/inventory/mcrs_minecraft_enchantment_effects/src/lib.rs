mod attributes;
mod bake;
mod item_damage;
mod slot_match;
mod table;
mod value;

pub use attributes::stack_modifiers;
pub use bake::{EnchantmentIssue, LootSources, bake_enchantment_effects};
pub use item_damage::damage_amount;
pub use table::EnchantmentEffects;
