#![recursion_limit = "256"]

mod plugin;
mod render_world;

pub use plugin::{EntityRenderPlugin, FigureViewSystems};
pub use render_world::{FigureDraw, FigureSurface};
