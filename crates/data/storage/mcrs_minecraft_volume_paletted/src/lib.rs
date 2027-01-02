#![deny(clippy::arithmetic_side_effects)]

mod paletted;
mod snapshot;

pub use paletted::{PalettedSection, PalettedSectionMut};
pub use snapshot::Snapshot;
