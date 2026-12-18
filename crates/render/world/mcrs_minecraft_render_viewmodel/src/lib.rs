mod animation;
mod arm;
mod bindings;
mod mesh;
mod pass;
mod plugin;
mod special_models;
mod state;

pub use animation::{
    EQUIP_RATE_PER_TICK, SWING_TICKS, VIEWMODEL_FOV_DEGREES, ViewmodelAnimationState,
    bare_arm_base_transform, bare_arm_swing_transform, bare_arm_transform, equip_offset,
    hand_sway_transform, held_item_base_transform, item_swing_transform, map_single_hand_transform,
    map_two_hand_transform, use_item_transform, viewmodel_projection, walk_bob_transform,
};
pub use arm::{ArmBuildInput, ArmMesh, ArmModel, HandSide, build_arm_mesh};
pub use mesh::{
    ArmVertex, ItemVertex, SpecialVertex, WorldItemVertex, WorldSpecialVertex,
    append_baked_item_vertices, append_special_vertices, append_world_item_vertices,
    append_world_special_vertices,
};
pub use plugin::ViewmodelPlugin;
pub use special_models::{
    SpecialQuad, append_held_map_quads, append_special_model_quads, build_held_map_quads,
    build_special_model_quads,
};
pub use state::{
    DEFAULT_SLIM_SKIN_PATH, DEFAULT_WIDE_SKIN_PATH, HeldItemRender, HeldMapMode, ItemUsePose,
    ViewmodelHandState, ViewmodelState, WorldHeldItems, load_default_viewmodel_skins,
    should_show_viewmodel, sync_extracted_viewmodel_state, sync_extracted_world_held_items,
};
