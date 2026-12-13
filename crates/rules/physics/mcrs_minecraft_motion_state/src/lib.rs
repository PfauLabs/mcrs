#![no_std]

extern crate alloc;

mod body;
mod category;
mod living;
mod motion_attributes;
mod motion_row;
mod orientation;
mod stuck_ignore;

pub use body::{Body, MoveFlags};
pub use category::Category;
pub use living::{CORPSE_REMOVAL_TICKS, Living, MotionEffects, MoveInput, Steering, Travel};
pub use motion_attributes::MotionAttributes;
pub use motion_row::MotionRow;
pub use orientation::Orientation;
pub use stuck_ignore::StuckIgnore;
