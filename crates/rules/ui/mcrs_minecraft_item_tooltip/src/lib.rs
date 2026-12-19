#![no_std]

extern crate alloc;

mod advanced_parts;
mod append_tooltip_parts;
mod attack_bases;
mod attribute_parts;
mod enchantment_parts;
mod listed_enchantments;
mod map_parts;
mod tooltip_display;
mod tooltip_inputs;
mod visible;

pub use append_tooltip_parts::{append_tooltip_parts, bracketed_name, item_name};
pub use attack_bases::AttackBases;
pub use tooltip_display::splits_lines;
pub use tooltip_inputs::{
    EnchantmentClass, EnchantmentEntry, ItemAvailability, MapId, MapSummary, TooltipDetail,
    TooltipInputs, TooltipView,
};
