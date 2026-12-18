mod entities;
mod entity_light;
mod glyph_page;
mod local_player_body;
mod name_tag;
mod player_skins;
mod sign_text;
mod sign_text_layout;
#[cfg(not(target_family = "wasm"))]
mod skin_download;
mod sleeping_beds;
mod third_person_items;
mod viewmodel_sync;

pub use entities::ClientEntityRenderPlugin;
pub use glyph_page::TextAssetsPlugin;
pub use local_player_body::LocalPlayerBodyPlugin;
pub use name_tag::{NameTagPlugin, NameTagVisibility};
pub use player_skins::{PlayerSkinsPlugin, ProfileSkins};
pub use sign_text::SignTextPlugin;
pub use third_person_items::{ThirdPersonItemsPlugin, posed_hand_item_transform};
pub use viewmodel_sync::{
    CROSSBOW_CHARGE_TICKS, DEFAULT_USE_DURATION_TICKS, ViewmodelSyncPlugin, item_use_duration,
};
