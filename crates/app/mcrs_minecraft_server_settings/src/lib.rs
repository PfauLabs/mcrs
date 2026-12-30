#![no_std]

extern crate alloc;

mod limit_setting;
mod reader;
mod server_settings;
mod setting_error;
mod world_settings;

pub use limit_setting::{LimitSetting, RateSetting};
pub use server_settings::{
    DimensionExecutorSetting, ForwardingProxies, LoginModeSetting, ReadModeSetting, Secret,
    ServerSettings,
};
pub use setting_error::{SettingError, SettingOutcome, SettingProblem};
pub use world_settings::WorldSettings;
