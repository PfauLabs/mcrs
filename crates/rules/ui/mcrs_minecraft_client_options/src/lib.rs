#![no_std]

mod client_options;
mod key_binds;
mod language_code;
mod options_error;
mod sound_volumes;

pub use client_options::{
    AttackIndicatorMode, CLOUD_DISTANCE_DEFAULT, CLOUD_DISTANCE_RANGE, ClientOptions, FOV_RANGE,
    MAX_FRAMERATE_RANGE, MAX_FRAMERATE_STEP, MENU_BACKGROUND_BLUR_RANGE, ParticleLevel,
    SIMULATION_DISTANCE_RANGE, VIEW_DISTANCE_DEFAULT, VIEW_DISTANCE_RANGE,
};
pub use key_binds::{BindKey, KeyBindAction, KeyBinds, KeyLabel};
pub use language_code::{LANGUAGE_CODE_MAX_LEN, LanguageCode};
pub use options_error::OptionsError;
pub use sound_volumes::{SoundCategory, SoundVolumes};
