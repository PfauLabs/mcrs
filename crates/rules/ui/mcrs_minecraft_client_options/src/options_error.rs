use crate::{
    BIOME_BLEND_RADIUS_RANGE, FOV_RANGE, MAX_FRAMERATE_RANGE, MAX_FRAMERATE_STEP,
    MENU_BACKGROUND_BLUR_RANGE, SIMULATION_DISTANCE_RANGE, VIEW_DISTANCE_RANGE,
};

#[derive(Clone, Copy, Debug, PartialEq, thiserror::Error)]
#[non_exhaustive]
pub enum OptionsError {
    #[error(
        "fov is {0}, expected {start} to {end} degrees",
        start = FOV_RANGE.start(),
        end = FOV_RANGE.end()
    )]
    Fov(u8),
    #[error("fov_effect_scale is {0}, expected 0 to 1")]
    FovEffectScale(f32),
    #[error("brightness is {0}, expected 0 to 1")]
    Brightness(f32),
    #[error(
        "view_distance is {0}, expected {start} to {end} columns",
        start = VIEW_DISTANCE_RANGE.start(),
        end = VIEW_DISTANCE_RANGE.end()
    )]
    ViewDistance(u8),
    #[error("sensitivity is {0}, expected 0 to 1")]
    Sensitivity(f32),
    #[error(
        "max_framerate is {0}, expected {start} to {end} frames per second in steps of {step}",
        start = MAX_FRAMERATE_RANGE.start(),
        end = MAX_FRAMERATE_RANGE.end(),
        step = MAX_FRAMERATE_STEP
    )]
    MaxFramerate(u16),
    #[error(
        "simulation_distance is {0}, expected {start} to {end} columns",
        start = SIMULATION_DISTANCE_RANGE.start(),
        end = SIMULATION_DISTANCE_RANGE.end()
    )]
    SimulationDistance(u8),
    #[error(
        "menu_background_blur is {0}, expected {start} to {end}",
        start = MENU_BACKGROUND_BLUR_RANGE.start(),
        end = MENU_BACKGROUND_BLUR_RANGE.end()
    )]
    MenuBackgroundBlur(u8),
    #[error(
        "biome_blend_radius is {0}, expected {start} to {end}",
        start = BIOME_BLEND_RADIUS_RANGE.start(),
        end = BIOME_BLEND_RADIUS_RANGE.end()
    )]
    BiomeBlendRadius(u8),
    #[error("text_background_opacity is {0}, expected 0 to 1")]
    TextBackgroundOpacity(f32),
}
