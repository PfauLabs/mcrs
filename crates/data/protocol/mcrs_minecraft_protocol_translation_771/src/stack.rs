use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_shape::SavedNbt;
use mcrs_minecraft_item_shape::{
    Cut, IdForm, NameTable, NodeId, Patch, ShapeError, Token, WireCheck, WireSink,
};
use mcrs_minecraft_protocol_translation_core::{Direction, Editor, TranslateError};
use mcrs_minecraft_protocol_translation_rules::slot_display;
use mcrs_minecraft_protocol_translation_rules::{
    AdvancementPosition, Count, MissingComponent, RecipeRules, RemovalCut, StackForm, StackRules,
    StackSplice, Stacks, TagForm, mapped_component, no_prelude,
};

use crate::body;

pub(crate) static RULES: StackRules = StackRules {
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
    text: |e, field| body::HOVERS.text(e, field),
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
    let shapes = &core.remaps().from.stacks;
    shapes.patch(input, level, &mut Splice { core })
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Special {
    Nbt,
    Holder,
}

struct Splice<'s, 'c, 'a, 'e> {
    core: &'s mut StackSplice<'c, 'a, 'e>,
}

impl Splice<'_, '_, '_, '_> {
    fn special(&self, component: ComponentType) -> Option<Special> {
        if self.core.direction() == Direction::Up {
            return None;
        }
        match self.core.component_key(component)? {
            DataComponentType::BlockEntityData
            | DataComponentType::EntityData
            | DataComponentType::BucketEntityData => Some(Special::Nbt),
            DataComponentType::UseRemainder
            | DataComponentType::ChargedProjectiles
            | DataComponentType::BundleContents
            | DataComponentType::Container => Some(Special::Holder),
            _ => None,
        }
    }
}

impl<'a> WireSink<'a> for Splice<'_, '_, 'a, '_> {
    type Mark = Count<'a>;

    fn entry(
        &mut self,
        table: NameTable,
        id: i32,
        form: IdForm,
        token: Token<'a>,
    ) -> Result<i32, ShapeError> {
        self.core.entry(table, id, form, token)
    }

    fn component(&mut self, raw: i32, token: Token<'a>) -> Result<Patch, ShapeError> {
        self.core.retarget_component(raw, token)
    }

    fn takes(&self, component: ComponentType) -> bool {
        self.special(component).is_some() || self.core.filters_debug_stick(component)
    }

    fn value(
        &mut self,
        walk: WireCheck<'_>,
        component: ComponentType,
        root: NodeId,
        input: &mut &'a [u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        if self.core.filters_debug_stick(component) {
            return self
                .core
                .debug_stick(&body::HOVERS, walk, root, input, level);
        }
        match self.special(component) {
            Some(Special::Holder) => self.core.holder(walk, root, input, level),
            Some(Special::Nbt) => self.core.rewrite_nbt(walk, root, input, level, |compound| {
                body::WALK.compound(&body::HOVERS, compound)
            }),
            None => walk.value(root, input, level, self),
        }
    }

    fn saved(&mut self, node: NodeId, nbt: Token<'a>) -> Result<SavedNbt, ShapeError> {
        self.core.saved_nbt(&body::HOVERS, node, nbt)
    }

    fn hold(&mut self, count: Token<'a>) -> Result<Count<'a>, ShapeError> {
        self.core.hold(count)
    }

    fn recount(&mut self, count: Count<'a>, kept: u32) -> Result<(), ShapeError> {
        self.core.recount(count, kept)
    }

    fn cut(&mut self, from: &'a [u8], to: &'a [u8], kind: Cut) -> Result<(), ShapeError> {
        self.core.cut(from, to, kind)
    }

    fn text(&mut self, token: Token<'a>) -> Result<(), ShapeError> {
        self.core.text(token)
    }
}
