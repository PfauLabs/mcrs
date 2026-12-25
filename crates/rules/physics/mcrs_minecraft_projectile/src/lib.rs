#![no_std]

mod body_hit;
mod flight;
mod turn;

pub use body_hit::{MAX_MARGIN, body_hit, hit_margin};
pub use flight::{Flight, FlightStep, Medium, ProjectileFamily};
pub use turn::{facing, turned};
