mod climate;
mod lightning;
mod precipitation;
mod roofs;
mod weather_bindings;
mod weather_render;
mod weather_render_plugin;

pub use climate::{BiomeClimate, BiomeClimateTable, PrecipitationKind};
pub use lightning::{
    LightningBoltState, LightningState, LightningVertex, build_lightning_vertices,
    lightning_flash_envelope,
};
pub use precipitation::{PrecipitationMesh, WeatherVertex, build_precipitation_mesh};
pub use roofs::{RoofSurface, Roofs, is_rain_blocking};
pub use weather_bindings::{
    WEATHER_FRAME_SIZE, WeatherFrameEntries, WeatherFrameUniform, WeatherTextureEntries,
};
pub use weather_render::{
    RAIN_TEXTURE, SNOW_TEXTURE, UNDERWATER_TEXTURE, WeatherTextures, load_weather_textures,
};
pub use weather_render_plugin::WeatherRenderPlugin;
