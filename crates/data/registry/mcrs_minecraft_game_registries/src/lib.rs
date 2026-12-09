#![recursion_limit = "256"]
pub mod chat_type;
pub mod chunk_generator;
#[rustfmt::skip]
pub mod registry_keys;
#[rustfmt::skip]
pub mod test_environment_definition_type_keys;
#[rustfmt::skip]
pub mod test_instance_type_keys;
#[rustfmt::skip]
pub mod world_preset_keys;
#[rustfmt::skip]
pub mod world_preset_tag_keys;
mod declaration_error;
pub mod dimension;
pub mod item;
pub mod item_table_inputs;
pub mod loaded_items;
pub mod packs;
pub mod registries;
pub mod registry_names;
pub mod sulfur_cube_archetype;
pub mod test_types;
pub mod variant;
pub mod worldgen;

pub use declaration_error::DeclarationError;
