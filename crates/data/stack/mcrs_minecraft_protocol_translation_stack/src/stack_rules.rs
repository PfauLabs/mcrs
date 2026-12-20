use alloc::vec::Vec;
use mcrs_minecraft_protocol_translation_core::Editor;
use mcrs_minecraft_protocol_translation_core::Part;
use mcrs_minecraft_protocol_translation_core::Remaps;
use mcrs_minecraft_protocol_translation_core::TranslateError;

use crate::splice::Stacks;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum TagForm {
    Name,
    HolderSet,
    KeptHolderSet,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum AdvancementPosition {
    InDisplay,
    AfterRequirements,
    KeptAfterRequirements,
}

pub type StackWalk = fn(&mut Stacks<'_>, &mut Editor<'_, '_>) -> Result<(), TranslateError>;

pub type RequiredWalk =
    fn(&mut Stacks<'_>, &mut Editor<'_, '_>, &mut Vec<u8>) -> Result<(), TranslateError>;

pub type SlotDisplayWalk =
    fn(&StackRules, &mut Stacks<'_>, &mut Editor<'_, '_>, u32) -> Result<(), TranslateError>;

pub type TextWalk = for<'a> fn(&mut Editor<'a, '_>, &Part<'a, ()>) -> Result<u64, TranslateError>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ItemPacketIds {
    pub set_cursor_item: i32,
    pub set_player_inventory: i32,
    pub set_equipment: i32,
    pub container_set_content: i32,
    pub container_set_slot: i32,
    pub merchant_offers: i32,
    pub update_recipes: i32,
    pub recipe_book_add: i32,
    pub place_ghost_recipe: i32,
    pub update_advancements: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ItemPackets {
    pub source: ItemPacketIds,
    pub target: ItemPacketIds,
}

pub struct StackRules {
    pub stack: StackWalk,
    pub template: StackWalk,
    pub required: RequiredWalk,
    pub slot_display: SlotDisplayWalk,
    pub component: fn(&Remaps, u32) -> Option<u32>,
    pub tags: TagForm,
    pub advancement: AdvancementPosition,
    pub text: TextWalk,
    pub items: ItemPackets,
}
