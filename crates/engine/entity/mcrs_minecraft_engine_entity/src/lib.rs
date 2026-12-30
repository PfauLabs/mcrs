#![no_std]

extern crate alloc;

mod entity_index;
mod player;
mod riding;

pub use entity_index::EntityIndex;
pub use entity_index::EntityIndexPlugin;
pub use player::Player;
pub use riding::Passengers;
pub use riding::Riding;
