#![no_std]

extern crate alloc;
#[cfg(feature = "std")]
extern crate std;

mod comparison;
mod conversion;
mod digits;
#[cfg(feature = "std")]
mod exponential;
mod interpolation;
mod removal;
mod sorted;

pub use comparison::{clamp_f32, max_f32, min_f32};
pub use conversion::{div_ceil_usize, floor_div, floor_mod};
pub use digits::{hex_value, parse_hex_u32};
#[cfg(feature = "std")]
pub use exponential::pow_f32;
pub use interpolation::{Float, lerp, remap, remap_clamped};
pub use removal::{swap_remove_first, try_remove};
pub use sorted::{
    Itself, SortKey, SortedVec, insert_after_equal, insert_sorted_by_key, remove_by_key,
    upsert_by_key,
};
