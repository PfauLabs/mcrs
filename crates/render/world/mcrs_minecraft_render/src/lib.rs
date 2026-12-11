#![recursion_limit = "256"]

mod fit_deferred_frame;
pub mod name_tag;
mod pass;
mod pipeline;
mod present;
mod show;
mod show_bindings;
pub mod sky;
mod sky_bindings;
mod terrain_plugin;
mod views;
pub mod world_text;
pub mod world_text_bindings;

pub use pipeline::{TERRAIN_PIPELINES, terrain_slot};
pub use show::{DepthDisplay, DepthSource};
pub use terrain_plugin::TerrainPlugin;
pub use views::{DebugView, DebugViews, SelectedView};
