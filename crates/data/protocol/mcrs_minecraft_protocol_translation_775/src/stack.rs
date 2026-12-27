use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_shape::CheckOnly;
use mcrs_minecraft_item_shape::Cut;
use mcrs_minecraft_item_shape::IdForm;
use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_item_shape::NodeId;
use mcrs_minecraft_item_shape::Patch;
use mcrs_minecraft_item_shape::PatchEntry;
use mcrs_minecraft_item_shape::SavedNbt;
use mcrs_minecraft_item_shape::Shape;
use mcrs_minecraft_item_shape::ShapeError;
use mcrs_minecraft_item_shape::Token;
use mcrs_minecraft_item_shape::WireCheck;
use mcrs_minecraft_item_shape::WireSink;
use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_translation_core::Direction;
use mcrs_minecraft_protocol_translation_core::Editor;
use mcrs_minecraft_protocol_translation_core::MALFORMED;
use mcrs_minecraft_protocol_translation_core::Remap;
use mcrs_minecraft_protocol_translation_core::TranslateError;
use mcrs_minecraft_protocol_translation_rules::slot_display;
use mcrs_minecraft_protocol_translation_rules::{
    AdvancementPosition, Component, Count, MissingComponent, NbtComponent, RecipeRules, RemovalCut,
    StackForm, StackRules, StackSplice, Stacks, TagForm, mapped_component, no_prelude,
};

use crate::body;

pub(crate) static RULES: StackRules = StackRules {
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
    shapes.patch(input, level, &mut Splice::new(core))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Special {
    Attributes,
    BlockEntity,
    Holder,
}

struct Splice<'s, 'c, 'a, 'e> {
    core: &'s mut StackSplice<'c, 'a, 'e>,
    taken: Option<&'a [u8]>,
}

impl<'s, 'c, 'a, 'e> Splice<'s, 'c, 'a, 'e> {
    fn new(core: &'s mut StackSplice<'c, 'a, 'e>) -> Self {
        Self { core, taken: None }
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

    fn nbt_component(&self, component: ComponentType) -> Option<NbtComponent> {
        let down = self.hop() == Direction::Down;
        self.core
            .nbt_component(&body::HOVERS, component)
            .filter(|_| down)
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
                walk.value(*item, input, inner, self)?;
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
            return match self.hop() {
                Direction::Down => self.core.rewrite_nbt(walk, root, input, level, |compound| {
                    body::WALK.compound(&body::HOVERS, compound)
                }),
                Direction::Up => walk.value(root, input, level, self),
            };
        }
        let Some(start) = self.taken else {
            return Err(self.core.fail(TranslateError::Internal));
        };
        walk.value(root, input, level, &mut CheckOnly)?;
        self.core.discard(start, input)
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
        let (source, target) = match self.core.component(raw, token)? {
            Component::Mapped { source, target } => (source, target),
            Component::Skip(patch) => return Ok(patch),
        };
        self.taken = None;
        let taken = u16::try_from(source)
            .ok()
            .is_some_and(|id| self.special(ComponentType(id)) == Some(Special::BlockEntity));
        if taken {
            self.taken = Some(token.at);
        }
        self.core.retarget(source, target, token)?;
        Ok(Patch::Keep(raw))
    }

    fn takes(&self, component: ComponentType) -> bool {
        self.special(component).is_some()
            || self.nbt_component(component).is_some()
            || self.core.filters_debug_stick(component)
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
            Some(Special::Attributes) => self.attributes(walk, root, input, level),
            Some(Special::BlockEntity) => self.block_entity(walk, root, input, level),
            Some(Special::Holder) => self.core.holder(walk, root, input, level),
            None => match self.nbt_component(component) {
                Some(nbt) => self
                    .core
                    .convert_nbt(&body::HOVERS, nbt, walk, root, input, level),
                None => walk.value(root, input, level, self),
            },
        }
    }

    fn walked(&mut self, entry: PatchEntry<'a>) -> Result<Patch, ShapeError> {
        self.core.walked(entry)
    }

    fn saved(&mut self, node: NodeId, nbt: Token<'a>) -> Result<SavedNbt, ShapeError> {
        match self.hop() {
            Direction::Up => Ok(SavedNbt::Kept),
            Direction::Down => self.core.saved_nbt(&body::HOVERS, node, nbt),
        }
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
