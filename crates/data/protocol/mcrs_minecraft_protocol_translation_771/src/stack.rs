use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_shape::ShapeError;
use mcrs_minecraft_protocol_translation_core::{Direction, Editor, TranslateError};
use mcrs_minecraft_protocol_translation_rules::ComponentAt;
use mcrs_minecraft_protocol_translation_rules::ComponentRule;
use mcrs_minecraft_protocol_translation_rules::Taken;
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

fn holds_stacks(core: &StackSplice<'_, '_, '_>, component: ComponentType) -> bool {
    core.direction() == Direction::Down
        && matches!(
            core.component_key(component),
            Some(
                DataComponentType::UseRemainder
                    | DataComponentType::ChargedProjectiles
                    | DataComponentType::BundleContents
                    | DataComponentType::Container
            )
        )
}

impl<'a> ComponentRule<'a> for Cases {
    fn component(
        &mut self,
        core: &mut StackSplice<'_, 'a, '_>,
        at: ComponentAt<'_, '_, 'a>,
    ) -> Result<Taken, ShapeError> {
        if !holds_stacks(core, at.component) {
            return Ok(Taken::No);
        }
        core.holder(at.walk, at.root, at.input, at.level)?;
        Ok(Taken::Yes)
    }
}
