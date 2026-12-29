#![no_std]

extern crate alloc;

mod age;
mod body;
mod body_rotation;
mod category;
mod fall_distance;
mod gait_state;
mod living;
mod motion_attributes;
mod motion_row;
mod orientation;
mod rotation;
mod stuck_ignore;
mod transform;
mod velocity;

pub use age::Age;
pub use body::{BodyState, MoveFlags, OnGround};
pub use body_rotation::BodyRotation;
pub use category::Category;
pub use fall_distance::FallDistance;
pub use gait_state::GaitState;
pub use living::{MotionEffects, MoveInput, Steering, TravelState, WantedRotation};
pub use motion_attributes::MotionAttributes;
pub use motion_row::MotionRow;
pub use orientation::OrientationState;
pub use rotation::Rotation;
pub use stuck_ignore::StuckIgnore;
pub use transform::Transform;
pub use velocity::Velocity;
