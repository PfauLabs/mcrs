#![recursion_limit = "256"]

pub mod block_outline;
mod block_outline_bindings;
pub mod name_tag;
mod pass;
mod pipeline;
mod roomy_buffer;
mod show;
mod show_bindings;
pub mod sky;
mod sky_bindings;
mod terrain_plugin;
mod texture_side;
mod views;
pub mod world_text;
pub mod world_text_bindings;

pub use pipeline::{TERRAIN_PIPELINES, Wireframe, terrain_slot};
pub use show::{DepthDisplay, DepthSource};
pub use terrain_plugin::TerrainPlugin;
pub use texture_side::{layered_image, texture_side};
pub use views::{DebugView, DebugViews, SelectedView};
