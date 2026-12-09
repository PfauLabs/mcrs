#![cfg_attr(
    test,
    expect(clippy::disallowed_types, reason = "test input is written as JSON")
)]

pub mod bake;
mod block_build;
pub mod block_catalog;
pub mod block_state_key;
pub mod catalog_failure;
pub mod item_model_asset;
pub mod item_model_bake;
pub mod item_model_context;
pub mod item_model_eval;
pub mod item_model_generator;
pub mod item_model_transform;
pub mod item_quad;
pub mod model_id;
pub mod model_stack_ext;
