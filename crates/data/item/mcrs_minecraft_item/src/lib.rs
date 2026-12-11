pub mod component;
mod component_value_seed;
pub mod definition;
pub mod dialog;
mod dye_color;
#[cfg(any(test, feature = "test-support"))]
#[doc(hidden)]
#[expect(
    clippy::panic,
    clippy::unwrap_used,
    reason = "test support reports a failure by panicking"
)]
pub mod harness;
pub mod hash_ops;
pub mod inventory;
mod item_hover_map;
pub mod kind;
mod map_only;
mod painting_variant_value;
pub mod patch;
pub mod stack;
mod unit_map;
mod wire;

pub use component::*;
#[cfg(feature = "bevy")]
pub use definition::Items;
pub use definition::{ItemDefinitions, ItemEntry, ItemTableError};
pub use dye_color::DyeColor;
pub use inventory::{LAST_HOTBAR_SLOT, slots};
pub use item_hover_map::ItemHoverMap;
pub use kind::{ItemComponentValue, ItemDataComponent};
pub use mcrs_minecraft_item_component_key::data_component_type_keys;
pub use painting_variant_value::PaintingVariantValue;
pub use patch::{ComponentMap, ComponentPatch};
pub use stack::{ItemStackValue, ItemStackWithSlot, ProtoStack, Template};

pub type Text<M = mcrs_minecraft_registries::Resolved> = mcrs_minecraft_text::Text<Template<M>>;
