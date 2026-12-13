pub mod definition;
pub mod dialog;
mod dispense_behavior;
mod dye_color;
pub mod inventory;
mod item_hover_map;
mod item_value;
mod namer_names;
mod painting_variant_value;
mod registry_names;
mod resolved_item;
mod resolver_names;
mod saved_item;

#[cfg(feature = "bevy")]
pub use definition::Items;
pub use definition::{ItemDefinitions, ItemEntry, ItemTableError};
pub use dispense_behavior::{DispenseAction, DispenseBehaviorValue, DispenseSound};
pub use dye_color::DyeColor;
pub use inventory::{LAST_HOTBAR_SLOT, slots};
pub use item_hover_map::ItemHoverMap;
pub use item_value::ItemValue;
pub use painting_variant_value::PaintingVariantValue;
pub use resolved_item::ResolvedItem;
pub use saved_item::{SavedItem, SavedItemError, ScratchNames};

pub type Text<M = mcrs_minecraft_registries::Resolved> = mcrs_minecraft_text::Text<ItemValue<M>>;
