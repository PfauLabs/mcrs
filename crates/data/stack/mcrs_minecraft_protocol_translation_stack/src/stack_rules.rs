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

pub struct StackRules {
    pub stack: StackWalk,
    pub template: StackWalk,
    pub required: RequiredWalk,
    pub slot_display: SlotDisplayWalk,
    pub component: fn(&Remaps, u32) -> Option<u32>,
    pub tags: TagForm,
    pub advancement: AdvancementPosition,
    pub text: TextWalk,
}
