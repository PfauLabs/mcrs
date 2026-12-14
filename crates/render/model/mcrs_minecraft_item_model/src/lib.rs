#![cfg_attr(
    test,
    expect(clippy::disallowed_types, reason = "test input is written as JSON")
)]

pub mod case_links;
pub mod component_case;
mod custom_model_data;
pub mod item_model_asset;
pub mod item_model_bake;
pub mod item_model_context;
pub mod item_model_error;
pub mod item_model_eval;
pub mod item_model_generator;
pub mod item_model_transform;
pub mod item_quad;
pub mod model_id;
pub mod model_stack_ext;
mod potion_contents;
