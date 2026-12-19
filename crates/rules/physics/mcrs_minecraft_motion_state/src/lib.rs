#![no_std]

extern crate alloc;

mod body;
mod category;
mod gait_state;
mod living;
mod motion_attributes;
mod motion_row;
mod orientation;
mod stuck_ignore;

pub use body::{Body, MoveFlags};
pub use category::Category;
pub use gait_state::GaitState;
pub use living::{CORPSE_REMOVAL_TICKS, MotionEffects, MoveInput, Steering, Travel};
pub use motion_attributes::MotionAttributes;
pub use motion_row::MotionRow;
pub use orientation::Orientation;
pub use stuck_ignore::StuckIgnore;
