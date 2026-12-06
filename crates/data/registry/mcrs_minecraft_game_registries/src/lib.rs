#![recursion_limit = "256"]
pub mod chat_type;
#[rustfmt::skip]
pub mod chat_type_keys;
#[rustfmt::skip]
pub mod enchantment_provider_keys;
#[rustfmt::skip]
pub mod registry_keys;
#[rustfmt::skip]
pub mod sulfur_cube_archetype_keys;
#[rustfmt::skip]
pub mod test_environment_definition_type_keys;
#[rustfmt::skip]
pub mod test_environment_keys;
#[rustfmt::skip]
pub mod test_instance_keys;
#[rustfmt::skip]
pub mod test_instance_type_keys;
#[rustfmt::skip]
pub mod trade_set_keys;
#[rustfmt::skip]
pub mod villager_trade_keys;
#[rustfmt::skip]
pub mod villager_trade_tag_keys;
#[rustfmt::skip]
pub mod world_preset_keys;
#[rustfmt::skip]
pub mod world_preset_tag_keys;
mod declaration_error;
pub mod dimension;
pub mod enchantment_provider;
pub mod entity;
pub mod item;
pub mod item_table_inputs;
pub mod loaded_items;
pub mod packs;
pub mod registries;
pub mod registry_load;
pub mod registry_names;
pub mod sulfur_cube_archetype;
#[cfg(all(feature = "test-support", not(target_family = "wasm")))]
pub mod test_corpus;
#[cfg(all(feature = "test-support", not(target_family = "wasm")))]
mod test_registries;
pub mod test_types;
pub mod variant;
pub mod villager_trade;
pub mod worldgen;

pub use declaration_error::DeclarationError;
