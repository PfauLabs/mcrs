#![no_std]

extern crate alloc;

mod air;
mod fire_ticks;

pub use air::{Air, AirStep, Breath, Lungs};
pub use fire_ticks::{
    BurnStep, FireContact, FireTicks, Flammability, FlammableKind, IgnitionOffer, Lava, TouchStep,
};
