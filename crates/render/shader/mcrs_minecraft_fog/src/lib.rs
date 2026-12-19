#![no_std]

mod fog_parameters;

pub use fog_parameters::{
    CameraMedium, CameraSubject, FogInputs, FogParameters, FogRamp, RainFog, UnderwaterVision,
    fog_value, ramp,
};
