#![no_std]

extern crate alloc;

mod reader;
mod server_settings;
mod setting_error;
mod world_settings;

pub use server_settings::{ForwardingProxies, LoginModeSetting, Secret, ServerSettings};
pub use setting_error::{SettingError, SettingOutcome, SettingProblem};
pub use world_settings::WorldSettings;
