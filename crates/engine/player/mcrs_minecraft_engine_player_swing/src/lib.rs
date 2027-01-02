#![no_std]

extern crate alloc;

mod swing;

pub use swing::{PendingPlayerSwings, PlayerSwingPlugin, SwingPlayer, SwingSource};
