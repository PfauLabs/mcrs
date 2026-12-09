#![no_std]

extern crate alloc;

mod dimension_generators;
mod running_dimensions;

pub use dimension_generators::DimensionGenerators;
pub use running_dimensions::{RunningDimension, RunningDimensions};
