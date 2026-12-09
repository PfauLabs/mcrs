#![no_std]

extern crate alloc;

mod counts_readback;
mod draw_tables;
mod draw_targets;
mod entity_gpu;
mod figure_gpu;
mod figure_targets;
mod frame_uniform;
mod gpu_buffers;
mod gpu_layouts;
mod gpu_pipelines;
mod height_threshold;
mod impostor_atlas;
mod rig_view;

pub use counts_readback::{CountsReadFailed, CountsTaken, EntityFrameCounts};
pub use draw_targets::DrawTargets;
pub use entity_gpu::{EntityGpu, PassQueries};
pub use figure_targets::FigureTargets;
pub use frame_uniform::FrameUniform;
pub use gpu_layouts::{passes_fit, tables_fit};
pub use height_threshold::{FULL_RIG_CAP, HeightThreshold};
pub use rig_view::{ComputePass, RigBuffer};
