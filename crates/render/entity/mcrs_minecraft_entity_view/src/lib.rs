mod entity_assets;
mod entity_view_plugin;
mod entity_views;
mod figure_view;
mod frame_posed;
mod game_look;
mod main_world;
mod player_skin;
mod slot_upload;
#[cfg(test)]
mod test_entity;

pub use entity_assets::{EntityAssets, SKIN_SLOTS};
pub use entity_view_plugin::{EntityPasses, EntityViewPlugin, entity_passes};
pub use entity_views::EntityViews;
pub use figure_view::{FigureFrame, FigureView};
pub use frame_posed::FramePosed;
pub use main_world::{CpuAnimation, EntityClock, EntitySlot, RecordedClip, RecordedClips};
pub use player_skin::{PlayerModel, PlayerSkin, SkinSlots, SkinUpload};
pub use slot_upload::{EntitySlotSystems, Freshness, SCATTER_FRESH, SlotArena, SlotUpload};
