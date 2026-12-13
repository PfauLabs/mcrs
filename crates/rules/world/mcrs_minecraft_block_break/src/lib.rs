#![no_std]

mod dig;
mod rate;

pub use dig::{Dig, Finish};
pub use rate::{Miner, rate};
