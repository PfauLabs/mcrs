#![no_std]

extern crate alloc;
#[cfg(feature = "std")]
extern crate std;

mod capacity;
mod comparison;
mod divisor;
#[cfg(feature = "std")]
mod exponential;
mod interpolation;
mod sorted;

pub use capacity::{clear_scratch, clear_scratch_to_peak, kept_capacity, scratch_capacity};
pub use comparison::{clamp_f32, floor_i32, max_f32, min_f32};
pub use divisor::Divisor;
#[cfg(feature = "std")]
pub use exponential::pow_f32;
pub use interpolation::{Float, Ticked, lerp, remap, remap_clamped};
pub use sorted::{ByFirst, Inserted, Itself, OnEqual, SortKey, SortValue, SortedVec};
