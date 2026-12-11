#![recursion_limit = "256"]

mod figure_draw;
mod plugin;
mod render_world;

pub use figure_draw::FigureDraw;
pub use plugin::{EntityRenderPlugin, FigureViewSystems};
pub use render_world::FigureSurface;
