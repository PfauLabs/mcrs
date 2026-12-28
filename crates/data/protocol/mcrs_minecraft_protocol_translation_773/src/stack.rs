use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_shape::Field;
use mcrs_minecraft_item_shape::NodeId;
use mcrs_minecraft_item_shape::Patch;
use mcrs_minecraft_item_shape::Shape;
use mcrs_minecraft_item_shape::ShapeError;
use mcrs_minecraft_item_shape::Token;
use mcrs_minecraft_item_shape::WireCheck;
use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_translation_core::Direction;
use mcrs_minecraft_protocol_translation_core::Editor;
use mcrs_minecraft_protocol_translation_core::TranslateError;
use mcrs_minecraft_protocol_translation_rules::ComponentAt;
use mcrs_minecraft_protocol_translation_rules::ComponentRule;
use mcrs_minecraft_protocol_translation_rules::HopSink;
use mcrs_minecraft_protocol_translation_rules::Taken;
use mcrs_minecraft_protocol_translation_rules::hop_patch;
use mcrs_minecraft_protocol_translation_rules::slot_display;
use mcrs_minecraft_protocol_translation_rules::{
    AdvancementPosition, MissingComponent, RecipeRules, RemovalCut, StackForm, StackRules,
    StackSplice, Stacks, TagForm, mapped_component, no_prelude,
};

use crate::body;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;

const TYPED: u8 = 1;
const PREDICATES: &str = "predicates";
const ANIMATION: &str = "animation";
const SPEAR: i32 = 11;
const OLDER_SPEAR: i32 = 5;

pub(crate) static RULES: StackRules = StackRules {
    nbt: &body::NBT_RULES,
    patch,
    prelude: no_prelude,
    slot_display,
    component: mapped_component,
    missing: MissingComponent::DropMarked,
    droppable: &[],
    removal_cut: RemovalCut::ByHistory,
    tags: TagForm::Name,
    displayed: StackForm::Stack,
    advancement: AdvancementPosition::InDisplay,
    recipes: RecipeRules::NATIVE,
};

pub fn down(stacks: &mut Stacks<'_>, editor: &mut Editor<'_, '_>) -> Result<(), TranslateError> {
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
    BlockPredicates,
    Consumable,
}

fn special(hop: Direction, key: DataComponentType) -> Option<Special> {
    match key {
        DataComponentType::CanPlaceOn | DataComponentType::CanBreak => {
            Some(Special::BlockPredicates)
        }
        DataComponentType::Consumable if hop == Direction::Down => Some(Special::Consumable),
        _ => None,
    }
}

fn split<'f>(
    fields: &'f [Field],
    name: &str,
) -> Result<(&'f [Field], &'f [Field], &'f [Field]), ShapeError> {
    let at = fields
        .iter()
        .position(|field| field.name == name)
        .ok_or(ShapeError::Malformed)?;
    let (head, rest) = fields.split_at_checked(at).ok_or(ShapeError::Malformed)?;
    let (field, tail) = rest.split_at_checked(1).ok_or(ShapeError::Malformed)?;
    Ok((head, field, tail))
}

#[derive(Default)]
struct Cases {
    block_predicate: bool,
}

struct Splice<'s, 'c, 'a, 'e> {
    core: &'s mut StackSplice<'c, 'a, 'e>,
    cases: &'s mut Cases,
}

impl<'s, 'c, 'a, 'e> Splice<'s, 'c, 'a, 'e> {
    fn sink(&mut self) -> HopSink<'_, 'c, 'a, 'e, Cases> {
        HopSink::new(self.core, self.cases)
    }

    fn hop(&self) -> Direction {
        self.core.direction()
    }

    fn special(&self, component: ComponentType) -> Option<Special> {
        special(self.hop(), self.core.component_key(component)?)
    }

    fn record(&self, walk: WireCheck<'_>, node: NodeId) -> Result<&'static [Field], ShapeError> {
        match walk.node(node) {
            Some(Shape::Record { fields, .. }) => Ok(fields),
            _ => Err(ShapeError::Malformed),
        }
    }

    fn block_predicates(
        &mut self,
        walk: WireCheck<'_>,
        root: NodeId,
        input: &mut &'a [u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        let Some(&Shape::List { item, single, .. }) = walk.node(root) else {
            return Err(self.core.fail(TranslateError::Internal));
        };
        let (head, predicates, tail) = split(self.record(walk, item)?, PREDICATES)?;
        let count = VarInt::decode(input).map_err(|_| ShapeError::Malformed)?.0;
        let count = u32::try_from(count).map_err(|_| ShapeError::Malformed)?;
        let items = single.nested_level(count, level);
        for _ in 0..count {
            walk.fields(head, input, items, &mut self.sink())?;
            self.cases.block_predicate = true;
            let walked = walk.fields(predicates, input, items, &mut self.sink());
            self.cases.block_predicate = false;
            walked?;
            walk.fields(tail, input, items, &mut self.sink())?;
        }
        Ok(())
    }

    fn consumable(
        &mut self,
        walk: WireCheck<'_>,
        root: NodeId,
        input: &mut &'a [u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        let (head, animation, tail) = split(self.record(walk, root)?, ANIMATION)?;
        walk.fields(head, input, level, &mut self.sink())?;
        let start = *input;
        let mut peek = start;
        let id = VarInt::decode(&mut peek)
            .map_err(|_| ShapeError::Malformed)?
            .0;
        if id == SPEAR {
            self.core.replace(start, peek, &VarInt(OLDER_SPEAR))?;
            *input = peek;
        } else {
            walk.fields(animation, input, level, &mut self.sink())?;
        }
        walk.fields(tail, input, level, &mut self.sink())
    }

    fn typed_key(&mut self, start: &'a [u8], token: Token<'a>) -> Result<(), ShapeError> {
        match self.hop() {
            Direction::Down => self.core.remove(start, token.at),
            Direction::Up => {
                let at = self.core.field(token.at, token.at)?;
                self.core.insert(&at, &TYPED)
            }
        }
    }
}

impl<'a> ComponentRule<'a> for Cases {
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
            Some(Special::BlockPredicates) => splice.block_predicates(walk, root, input, level)?,
            Some(Special::Consumable) => splice.consumable(walk, root, input, level)?,
            None => return Ok(Taken::No),
        }
        Ok(Taken::Yes)
    }

    fn predicate(
        &mut self,
        core: &mut StackSplice<'_, 'a, '_>,
        id: i32,
        start: &'a [u8],
        token: Token<'a>,
    ) -> Result<Patch, ShapeError> {
        if self.block_predicate {
            Splice {
                core: &mut *core,
                cases: self,
            }
            .typed_key(start, token)?;
        }
        core.predicate(id, token)
    }

    fn header(
        &mut self,
        core: &mut StackSplice<'_, 'a, '_>,
        raw: i32,
        token: Token<'a>,
    ) -> Result<Patch, ShapeError> {
        if self.block_predicate {
            return Ok(Patch::Drop(raw));
        }
        core.retarget_component(raw, token)
    }
}
