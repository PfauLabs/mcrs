#![deny(clippy::arithmetic_side_effects)]

mod paletted;
mod snapshot;
mod sparse;

pub use paletted::{PalettedSection, PalettedSectionMut};
pub use snapshot::{SharedSection, Snapshot};
pub use sparse::SparseVolume;
