#![no_std]

extern crate alloc;

mod body;
mod category;
mod living;
mod motion_attributes;
mod motion_effects;
mod motion_row;
mod move_flags;
mod orientation;
mod stuck_ignore;

pub use body::Body;
pub use category::Category;
pub use living::CORPSE_REMOVAL_TICKS;
pub use living::Living;
pub use living::MoveInput;
pub use living::Steering;
pub use living::Travel;
pub use motion_attributes::MotionAttributes;
pub use motion_effects::MotionEffects;
pub use motion_row::MotionRow;
pub use move_flags::MoveFlags;
pub use orientation::Orientation;
pub use stuck_ignore::StuckIgnore;
