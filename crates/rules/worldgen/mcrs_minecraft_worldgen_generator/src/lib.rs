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

pub mod plan_error;
pub mod world_tables;
pub use stages::DecorationScratch;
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
pub mod structure_freeze_error;
pub mod structure_place;
pub mod structures;
pub mod trees;
pub use beta_ores::{BetaOreBlockIds, place_all_ores};
