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
mod pushable;
mod stuck_ignore;
mod travel_gate;

pub use age::Age;
pub use body::{BodyState, MoveFlags};
pub use category::Category;
pub use climb_rule::ClimbRule;
pub use fluid_contact::{FluidContact, fluid_jump_threshold};
pub use gait_state::GaitState;
pub use living::{MotionEffects, MoveInput, Steering, TravelState, WantedRotation};
pub use motion_attributes::MotionAttributes;
pub use motion_row::{MotionRow, motion_row, moves_as_living};
pub use orientation::OrientationState;
pub use pushable::Pushable;
pub use stuck_ignore::StuckIgnore;
pub use travel_gate::TravelGate;
