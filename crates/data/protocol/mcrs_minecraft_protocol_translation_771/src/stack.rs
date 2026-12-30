use mcrs_minecraft_item_shape::ShapeError;
use mcrs_minecraft_protocol_translation_core::{Editor, TranslateError};
use mcrs_minecraft_protocol_translation_rules::ComponentRule;
use mcrs_minecraft_protocol_translation_rules::hop_patch;
use mcrs_minecraft_protocol_translation_rules::slot_display;
use mcrs_minecraft_protocol_translation_rules::{
    AdvancementPosition, MissingComponent, RecipeRules, RemovalCut, StackForm, StackRules,
    StackSplice, Stacks, TagForm, mapped_component, no_prelude,
};

use crate::body;

pub(crate) static RULES: StackRules = StackRules {
    nbt: &body::NBT_RULES,
    patch,
    prelude: no_prelude,
    slot_display,
    component: mapped_component,
    missing: MissingComponent::Fail,
    droppable: &[],
    removal_cut: RemovalCut::Counted,
    tags: TagForm::Name,
    displayed: StackForm::Stack,
    advancement: AdvancementPosition::InDisplay,
    recipes: RecipeRules::NATIVE,
};

pub(crate) fn down(
    stacks: &mut Stacks<'_>,
    editor: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    RULES.down(stacks, editor)
}

fn patch<'a>(
    core: &mut StackSplice<'_, 'a, '_>,
    input: &mut &'a [u8],
    level: u32,
) -> Result<(), ShapeError> {
    hop_patch(core, input, level, Cases)
}

struct Cases;

impl ComponentRule<'_> for Cases {}
