#![recursion_limit = "256"]

mod column_supply;
mod generated_ticks;
mod generation_input;
mod generation_stage;
#[cfg(test)]
mod generation_tests;
mod locate;
mod noise_plugin;
mod plan_dimensions;
mod read_templates;
mod recency;
mod world_generation;

pub use locate::LocateCommandPlugin;
pub use noise_plugin::{NoiseWorldgenPlugin, WorldGenerationSet};
pub use read_templates::read_templates;
pub use world_generation::WorldGeneration;
