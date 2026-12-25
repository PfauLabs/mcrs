#![no_std]

mod blend_radius;
mod client_options;
mod options_error;

pub use blend_radius::BlendRadius;
pub use client_options::{
    ClientOptions, FOV_RANGE, MAX_FRAMERATE_RANGE, MAX_FRAMERATE_STEP, MENU_BACKGROUND_BLUR_RANGE,
    SIMULATION_DISTANCE_RANGE, TextBackground, VIEW_DISTANCE_DEFAULT, VIEW_DISTANCE_RANGE,
};
pub use options_error::OptionsError;
