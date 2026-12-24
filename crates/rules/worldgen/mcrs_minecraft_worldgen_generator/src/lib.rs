#![expect(
    clippy::indexing_slicing,
    reason = "the panics in this crate are not yet replaced by errors or by code that cannot panic"
)]

mod generate_area;
pub mod plan_error;
pub mod world_tables;
pub use generate_area::generate_area;
pub mod beta_ores;
mod feature_compile;
pub mod feature_program;
mod feature_templates;
pub mod features;
pub mod generator;
pub mod resolver;
pub mod stages;
pub mod structure_place;
pub mod structures;
pub mod trees;
pub use beta_ores::{BetaOreBlockIds, place_all_ores};
