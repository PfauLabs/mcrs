#![recursion_limit = "256"]

mod counts_readback;
mod draw_tables;
mod draw_targets;
mod entity_gpu;
mod figure_draw;
mod figure_gpu;
mod figure_targets;
mod frame_uniform;
mod gpu_buffers;
mod gpu_layouts;
mod gpu_pipelines;
mod height_threshold;
mod impostor_atlas;
mod plugin;
mod render_world;
mod rig_view;

pub use counts_readback::EntityFrameCounts;
pub use draw_targets::DrawTargets;
pub use entity_gpu::{EntityGpu, PassQueries};
pub use figure_draw::FigureDraw;
pub use figure_targets::FigureTargets;
pub use frame_uniform::FrameUniform;
pub use height_threshold::HeightThreshold;
pub use plugin::{EntityRenderPlugin, FigureViewSystems};
pub use render_world::FULL_RIG_CAP;
pub use rig_view::{ComputePass, RigBuffer};
