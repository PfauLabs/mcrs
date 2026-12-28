#![no_std]

extern crate alloc;

mod age;
mod body;
mod category;
mod climb_rule;
mod fluid_contact;
mod gait_state;
mod living;
mod motion_attributes;
mod motion_row;
mod orientation;
mod stuck_ignore;

pub use age::Age;
pub use body::{BodyState, MoveFlags, OnGround};
pub use category::Category;
pub use climb_rule::ClimbRule;
pub use fluid_contact::{FluidContact, fluid_jump_threshold};
pub use gait_state::GaitState;
pub use living::{MotionEffects, MoveInput, Steering, TravelState, WantedRotation};
pub use motion_attributes::MotionAttributes;
pub use motion_row::MotionRow;
pub use motion_row::SINKER_FLUID_JUMP;
pub use orientation::OrientationState;
pub use stuck_ignore::StuckIgnore;
