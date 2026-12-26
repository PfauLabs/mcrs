#![no_std]
extern crate alloc;

pub mod chunk_generator;
pub mod dimension;
mod dimension_recipe;
#[rustfmt::skip]
pub mod registry_keys;
pub mod world_preset;
#[rustfmt::skip]
pub mod world_preset_keys;
#[rustfmt::skip]
pub mod world_preset_tag_keys;

pub use dimension_recipe::DimensionRecipe;
