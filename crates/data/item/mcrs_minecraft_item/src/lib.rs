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
mod item_value;
pub mod kind;
mod map_only;
mod namer_names;
mod painting_variant_value;
pub mod patch;
mod registry_names;
mod resolved_item;
mod resolver_names;
mod saved_item;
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
pub use item_value::ItemValue;
pub use kind::{ItemComponentValue, ItemDataComponent};
pub use mcrs_minecraft_item_component_key::data_component_type_keys;
pub use painting_variant_value::PaintingVariantValue;
pub use patch::{ComponentMap, ComponentPatch};
pub use resolved_item::ResolvedItem;
pub use saved_item::{SavedItem, SavedItemError};
pub use stack::{ItemStackValue, ItemStackWithSlot, ProtoStack, Template};

pub type Text<M = mcrs_minecraft_registries::Resolved> = mcrs_minecraft_text::Text<ItemValue<M>>;
