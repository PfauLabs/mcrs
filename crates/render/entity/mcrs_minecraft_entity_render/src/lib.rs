#![recursion_limit = "256"]

mod counts_readback;
mod draw_tables;
mod draw_targets;
mod entity_assets;
mod entity_assets_build;
mod entity_gpu;
mod entity_views;
mod figure_draw;
mod figure_gpu;
mod figure_targets;
mod figure_view;
mod frame_posed;
mod frame_uniform;
mod gpu_buffers;
mod gpu_layouts;
mod gpu_pipelines;
mod height_threshold;
mod impostor_atlas;
mod main_world;
mod player_skin;
mod plugin;
mod render_world;
mod rig_view;
mod slot_upload;
#[cfg(test)]
mod test_entity;

pub use counts_readback::EntityFrameCounts;
pub use draw_targets::DrawTargets;
pub use entity_assets::EntityAssets;
pub use entity_gpu::{EntityGpu, PassQueries};
pub use entity_views::EntityViews;
pub use figure_draw::FigureDraw;
pub use figure_targets::FigureTargets;
pub use figure_view::{FigureFrame, FigureView};
pub use frame_posed::FramePosed;
pub use frame_uniform::FrameUniform;
pub use height_threshold::HeightThreshold;
pub use main_world::{CpuAnimation, EntityClock, EntitySlot, RecordedClip, RecordedClips};
pub use player_skin::{PlayerModel, PlayerSkin, SKIN_SLOTS};
pub use plugin::{
    EntityPasses, EntityRenderPlugin, EntitySlotSystems, FigureViewSystems, entity_passes,
};
pub use render_world::FULL_RIG_CAP;
pub use rig_view::{ComputePass, RigBuffer};
pub use slot_upload::{RecordRange, SlotArena, SlotUpload};
