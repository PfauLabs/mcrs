#![no_std]

mod client_options;
mod options_error;

pub use client_options::{
    BIOME_BLEND_RADIUS_DEFAULT, BIOME_BLEND_RADIUS_RANGE, ClientOptions, FOV_RANGE,
    MAX_FRAMERATE_RANGE, MAX_FRAMERATE_STEP, MENU_BACKGROUND_BLUR_RANGE, SIMULATION_DISTANCE_RANGE,
    TextBackground, VIEW_DISTANCE_DEFAULT, VIEW_DISTANCE_RANGE,
};
pub use options_error::OptionsError;
