mod bindings;
mod geometry;
mod overlay_state;
mod pass;
mod plugin;

pub use geometry::{
    CRACK_OFFSET, CrackVertex, OutlineVertex, append_outline_vertices, crack_quads, outline_edges,
    should_show_outline,
};
pub use overlay_state::{
    BlockOverlay, CrackOverlay, DESTROY_STAGE_COUNT, DESTROY_STAGE_PATHS, SelectionTarget,
    load_destroy_stages,
};
pub use plugin::BlockOverlayPlugin;
