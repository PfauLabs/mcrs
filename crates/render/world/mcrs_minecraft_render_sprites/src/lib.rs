#![recursion_limit = "256"]

mod render_sprites_plugin;
mod sprite_animations;
mod sprite_upload;
mod sprites;
mod staging;
mod texture;
mod words;

pub use render_sprites_plugin::RenderSpritesPlugin;
pub use sprite_animations::PinnedTick;
pub use sprite_upload::{Animation, AtlasUpdate, STILL, SpriteUpload};
pub use sprites::{SpriteBudget, Sprites, SpritesSystems, tint_texel};
pub use staging::Staging;
pub use texture::{ShortTints, TooManyLayers, stage_tint_square};
pub use words::{HEADROOM, Staged, TexelStaging, Words, world_shader_defs};
