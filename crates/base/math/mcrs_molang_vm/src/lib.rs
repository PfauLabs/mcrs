#![no_std]

extern crate alloc;

mod scalar;
mod subject;

pub use scalar::ScalarVm;
pub use subject::{QueryValues, Subject, Variables};
