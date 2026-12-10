#![expect(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    reason = "the panics in this crate are not yet replaced by errors or by code that cannot panic"
)]
#![cfg_attr(
    test,
    expect(clippy::disallowed_types, reason = "test input is written as JSON")
)]

pub mod dimension_plan;
mod generation_scratch;
pub mod plan_error;
pub mod world_tables;
pub mod world_tables_error;
pub use generation_scratch::{DecorationScratch, GenerationScratch};
mod generate_area;
pub mod template_names;
pub use generate_area::generate_area;
pub mod beta_ores;
mod feature_compile;
pub mod feature_program;
pub mod features;
pub mod generator;
pub mod resolver;
pub mod stages;
pub mod structures;
pub mod trees;
pub use beta_ores::{BetaOreBlockIds, place_all_ores};
