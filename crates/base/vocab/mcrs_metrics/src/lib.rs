#![no_std]

extern crate alloc;

mod histogram;
mod page;
mod tally;

pub use histogram::Histogram;
pub use page::{Family, Page};
pub use tally::{Label, Tally};
