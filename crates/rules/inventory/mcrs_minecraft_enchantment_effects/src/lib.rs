mod attack_damage;
mod attributes;
mod bake;
mod conditional;
mod damage_protection;
mod effect_inputs;
mod enchanted_hit;
mod item_damage;
mod table;
mod value;

pub use attack_damage::attack_damage;
pub use attributes::stack_modifiers;
pub use bake::{EnchantmentIssue, LootSources, bake_enchantment_effects};
pub use damage_protection::damage_protection;
pub use effect_inputs::EffectInputs;
pub use enchanted_hit::EnchantedHit;
pub use item_damage::item_damage;
pub use table::{EnchantmentEffects, UnsupportedEffect};
