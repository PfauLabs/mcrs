#![no_std]

extern crate alloc;

mod channel_class;
mod pure_program;
mod wgsl;

pub use channel_class::{ChannelClass, InputRange, StateReason};
pub use pure_program::{PureInput, PureInstr, PureProgram, Register};
pub use wgsl::{LIBRARY, lower, write_function};
