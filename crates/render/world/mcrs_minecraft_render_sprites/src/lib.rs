#![recursion_limit = "256"]

mod render_sprites_plugin;
mod sprite_animations;
mod sprite_upload;
mod sprites;
mod staging;
mod texture;
mod words;

pub use render_sprites_plugin::RenderSpritesPlugin;
pub use sprite_upload::{Animation, AtlasUpdate, STILL, SpriteUpload};
pub use sprites::{SpriteBudget, Sprites, SpritesSystems};
pub use staging::Staging;
pub use texture::TooManyLayers;
pub use words::{HEADROOM, Staged, TexelStaging, Words, world_shader_defs};
