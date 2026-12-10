mod advance_tick_velocities;
mod entities;
mod entity_light;
mod glyph_page;
mod local_player_body;
mod name_tag;
mod name_tag_visibility;
mod player_skins;
mod sign_text;
mod sign_text_layout;
#[cfg(not(target_family = "wasm"))]
mod skin_download;
mod sleeping_beds;

pub use entities::ClientEntityRenderPlugin;
pub use glyph_page::TextAssetsPlugin;
pub use local_player_body::{LocalPlayerBody, LocalPlayerBodyPlugin};
pub use name_tag::NameTagPlugin;
pub use name_tag_visibility::NameTagVisibility;
pub use player_skins::{PlayerSkinsPlugin, ProfileSkins};
pub use sign_text::SignTextPlugin;
