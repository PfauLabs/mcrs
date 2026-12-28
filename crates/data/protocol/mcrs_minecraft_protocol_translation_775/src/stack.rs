use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_shape::CheckOnly;
use mcrs_minecraft_item_shape::NodeId;
use mcrs_minecraft_item_shape::Patch;
use mcrs_minecraft_item_shape::SavedNbt;
use mcrs_minecraft_item_shape::Shape;
use mcrs_minecraft_item_shape::ShapeError;
use mcrs_minecraft_item_shape::Token;
use mcrs_minecraft_item_shape::WireCheck;
use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_translation_core::Direction;
use mcrs_minecraft_protocol_translation_core::Editor;
use mcrs_minecraft_protocol_translation_core::MALFORMED;
use mcrs_minecraft_protocol_translation_core::Remap;
use mcrs_minecraft_protocol_translation_core::TranslateError;
use mcrs_minecraft_protocol_translation_rules::ComponentAt;
use mcrs_minecraft_protocol_translation_rules::ComponentRule;
use mcrs_minecraft_protocol_translation_rules::HopSink;
use mcrs_minecraft_protocol_translation_rules::Taken;
use mcrs_minecraft_protocol_translation_rules::hop_patch;
use mcrs_minecraft_protocol_translation_rules::slot_display;
use mcrs_minecraft_protocol_translation_rules::{
    AdvancementPosition, Component, MissingComponent, RecipeRules, RemovalCut, StackForm,
    StackRules, StackSplice, Stacks, TagForm, mapped_component, no_prelude,
};

use crate::body;

pub(crate) static RULES: StackRules = StackRules {
    nbt: &body::NBT_RULES,
    patch,
    prelude: no_prelude,
    slot_display,
    component: mapped_component,
    missing: MissingComponent::DropMarked,
    droppable: &[],
    removal_cut: RemovalCut::Counted,
    tags: TagForm::Name,
    displayed: StackForm::Template,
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
    hop_patch(core, input, level, Cases::default())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Special {
    Attributes,
    BlockEntity,
    Holder,
}

#[derive(Default)]
struct Cases<'a> {
    taken: Option<&'a [u8]>,
}

struct Splice<'s, 'c, 'a, 'e> {
    core: &'s mut StackSplice<'c, 'a, 'e>,
    cases: &'s mut Cases<'a>,
}

impl<'s, 'c, 'a, 'e> Splice<'s, 'c, 'a, 'e> {
    fn sink(&mut self) -> HopSink<'_, 'c, 'a, 'e, Cases<'a>> {
        HopSink::new(self.core, self.cases)
    }

    fn hop(&self) -> Direction {
        self.core.direction()
    }

    fn required(&mut self, remap: Option<Remap>) -> Result<Remap, ShapeError> {
        remap.ok_or_else(|| self.core.fail(TranslateError::Internal))
    }

    fn special(&self, component: ComponentType) -> Option<Special> {
        let key = self.core.component_key(component)?;
        match (self.hop(), key) {
            (Direction::Down, DataComponentType::AttributeModifiers) => Some(Special::Attributes),
            (_, DataComponentType::BlockEntityData) => Some(Special::BlockEntity),
            (
                Direction::Down,
                DataComponentType::UseRemainder
                | DataComponentType::ChargedProjectiles
                | DataComponentType::BundleContents
                | DataComponentType::Container,
            ) => Some(Special::Holder),
            _ => None,
        }
    }

    fn attributes(
        &mut self,
        walk: WireCheck<'_>,
        root: NodeId,
        input: &mut &'a [u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        let Some(Shape::List { item, .. }) = walk.node(root) else {
            return Err(self.core.fail(TranslateError::Internal));
        };
        let attributes = self.required(self.core.remaps().attribute)?;
        let at = *input;
        let listed = VarInt::decode(input)
            .map_err(|_| self.core.fail(MALFORMED))?
            .0;
        let count = self.core.field(at, input)?;
        let inner = level.saturating_add(1);
        let mut kept: u32 = 0;
        for _ in 0..listed {
            let start = *input;
            let mut peek = *input;
            let attribute = VarInt::decode(&mut peek)
                .map_err(|_| self.core.fail(MALFORMED))?
                .0;
            let known = u32::try_from(attribute)
                .ok()
                .and_then(|id| attributes.get(id))
                .is_some();
            if known {
                walk.value(*item, input, inner, &mut self.sink())?;
                kept = kept.saturating_add(1);
            } else {
                walk.value(*item, input, inner, &mut CheckOnly)?;
                self.core.remove(start, input)?;
                self.core.count(1);
            }
        }
        if i64::from(kept) == i64::from(listed) {
            return Ok(());
        }
        self.core.recount_field(count, kept)
    }

    fn block_entity(
        &mut self,
        walk: WireCheck<'_>,
        component: ComponentType,
        root: NodeId,
        input: &mut &'a [u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        let types = self.required(self.core.remaps().block_entity_type)?;
        let mut peek = *input;
        let id = VarInt::decode(&mut peek)
            .map_err(|_| self.core.fail(MALFORMED))?
            .0;
        let known = u32::try_from(id)
            .ok()
            .and_then(|id| types.get(id))
            .is_some();
        if known {
            let Some(rows) = self.core.nbt_component(component) else {
                return Err(self.core.fail(TranslateError::Internal));
            };
            return self.core.convert_nbt(rows, walk, root, input, level);
        }
        let Some(start) = self.cases.taken else {
            return Err(self.core.fail(TranslateError::Internal));
        };
        walk.value(root, input, level, &mut CheckOnly)?;
        self.core.discard(start, input)
    }
}

impl<'a> ComponentRule<'a> for Cases<'a> {
    fn component(
        &mut self,
        core: &mut StackSplice<'_, 'a, '_>,
        at: ComponentAt<'_, '_, 'a>,
    ) -> Result<Taken, ShapeError> {
        let ComponentAt {
            walk,
            component,
            root,
            input,
            level,
        } = at;
        let mut splice = Splice { core, cases: self };
        match splice.special(component) {
            Some(Special::Attributes) => splice.attributes(walk, root, input, level)?,
            Some(Special::BlockEntity) => {
                splice.block_entity(walk, component, root, input, level)?;
            }
            Some(Special::Holder) => splice.core.holder(walk, root, input, level)?,
            None => return Ok(Taken::No),
        }
        Ok(Taken::Yes)
    }

    fn header(
        &mut self,
        core: &mut StackSplice<'_, 'a, '_>,
        raw: i32,
        token: Token<'a>,
    ) -> Result<Patch, ShapeError> {
        let (source, target) = match core.component(raw, token)? {
            Component::Mapped { source, target } => (source, target),
            Component::Skip(patch) => return Ok(patch),
        };
        self.taken = None;
        let splice = Splice {
            core: &mut *core,
            cases: self,
        };
        let taken = u16::try_from(source)
            .ok()
            .is_some_and(|id| splice.special(ComponentType(id)) == Some(Special::BlockEntity));
        if taken {
            self.taken = Some(token.at);
        }
        core.retarget(source, target, token)?;
        Ok(Patch::Keep(raw))
    }

    fn saved(
        &mut self,
        core: &mut StackSplice<'_, 'a, '_>,
        node: NodeId,
        nbt: Token<'a>,
    ) -> Result<SavedNbt, ShapeError> {
        if core.direction() == Direction::Up {
            return Ok(SavedNbt::Kept);
        }
        core.saved_nbt(node, nbt)
    }
}
