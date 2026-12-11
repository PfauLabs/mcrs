#[cfg(all(feature = "test-support", not(target_family = "wasm")))]
pub mod gui_test_app;
#[cfg(all(feature = "test-support", not(target_family = "wasm")))]
pub mod gui_test_assets;
mod in_game_gradient;
mod outlined_box;
mod sprite_draw;
mod text_draw;
mod texture_tile;
mod tooltip;

pub use in_game_gradient::{DIM_BOTTOM, DIM_TOP};
pub use outlined_box::{BLACK, draw_outlined_box};
pub use sprite_draw::draw_sprite;
pub use text_draw::{
    Shadow, draw_centered_text, draw_glyphs, draw_str, draw_text, draw_tinted_text, shadow_color,
};
pub use texture_tile::tile_texture;
pub use tooltip::{LineGap, Tooltip};
