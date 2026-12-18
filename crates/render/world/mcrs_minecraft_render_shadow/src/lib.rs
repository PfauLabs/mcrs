mod bindings;
mod pass;
mod plugin;
mod shadow;

pub use plugin::EntityShadowPlugin;
pub use shadow::{
    EntityShadows, MAX_SHADOW_VERTICES, SHADOW_MAX_DISTANCE, SHADOW_MAX_HEIGHT,
    SHADOW_SURFACE_OFFSET, SHADOW_TEXTURE_PATH, ShadowCaster, ShadowSettings, ShadowSurface,
    ShadowVertex, build_shadow_vertices, load_shadow_texture,
};
