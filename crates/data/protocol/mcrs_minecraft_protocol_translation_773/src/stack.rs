use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_shape::Cut;
use mcrs_minecraft_item_shape::Field;
use mcrs_minecraft_item_shape::IdForm;
use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_item_shape::NodeId;
use mcrs_minecraft_item_shape::Patch;
use mcrs_minecraft_item_shape::PatchEntry;
use mcrs_minecraft_item_shape::Shape;
use mcrs_minecraft_item_shape::ShapeError;
use mcrs_minecraft_item_shape::Token;
use mcrs_minecraft_item_shape::WireCheck;
use mcrs_minecraft_item_shape::WireSink;
use mcrs_minecraft_item_shape_codec::SavedPlace;
use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_translation_core::Direction;
use mcrs_minecraft_protocol_translation_core::Editor;
use mcrs_minecraft_protocol_translation_core::TranslateError;
use mcrs_minecraft_protocol_translation_rules::slot_display;
use mcrs_minecraft_protocol_translation_rules::{
    AdvancementPosition, Count, MissingComponent, RecipeRules, RemovalCut, StackForm, StackRules,
    StackSplice, Stacks, TagForm, mapped_component, no_prelude,
};

use crate::saved::{self};
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;

const TYPED: u8 = 1;
const PREDICATES: &str = "predicates";
const ANIMATION: &str = "animation";
const SPEAR: i32 = 11;
const OLDER_SPEAR: i32 = 5;

pub(crate) static RULES: StackRules = StackRules {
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
    text: |e, field| saved::HOVERS.text(e, field),
};

pub fn down(stacks: &mut Stacks<'_>, editor: &mut Editor<'_, '_>) -> Result<(), TranslateError> {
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

struct Splice<'s, 'c, 'a, 'e> {
    core: &'s mut StackSplice<'c, 'a, 'e>,
    block_predicate: bool,
}

impl<'s, 'c, 'a, 'e> Splice<'s, 'c, 'a, 'e> {
    fn new(core: &'s mut StackSplice<'c, 'a, 'e>) -> Self {
        Self {
            core,
            block_predicate: false,
        }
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
            walk.fields(head, input, items, self)?;
            self.block_predicate = true;
            let walked = walk.fields(predicates, input, items, self);
            self.block_predicate = false;
            walked?;
            walk.fields(tail, input, items, self)?;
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
        walk.fields(head, input, level, self)?;
        let start = *input;
        let mut peek = start;
        let id = VarInt::decode(&mut peek)
            .map_err(|_| ShapeError::Malformed)?
            .0;
        if id == SPEAR {
            self.core.replace(start, peek, &VarInt(OLDER_SPEAR))?;
            *input = peek;
        } else {
            walk.fields(animation, input, level, self)?;
        }
        walk.fields(tail, input, level, self)
    }

    fn typed_key(&mut self, token: Token<'a>) -> Result<(), ShapeError> {
        match self.hop() {
            Direction::Down => {
                let source = self.core.source();
                let from = source
                    .len()
                    .checked_sub(token.at.len())
                    .and_then(|offset| offset.checked_sub(1))
                    .and_then(|offset| source.get(offset..));
                let Some(from) = from else {
                    return Err(self.core.fail(TranslateError::Internal));
                };
                self.core.remove(from, token.at)
            }
            Direction::Up => {
                let at = self.core.field(token.at, token.at)?;
                self.core.insert(&at, &TYPED)
            }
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
        if self.block_predicate && table == NameTable::DataComponentPredicateType {
            self.typed_key(token)?;
        }
        self.core.entry(table, id, form, token)
    }

    fn component(&mut self, raw: i32, token: Token<'a>) -> Result<Patch, ShapeError> {
        if self.block_predicate {
            return Ok(Patch::Drop(raw));
        }
        self.core.retarget_component(raw, token)
    }

    fn takes(&self, component: ComponentType) -> bool {
        self.special(component).is_some()
    }

    fn value(
        &mut self,
        walk: WireCheck<'_>,
        component: ComponentType,
        root: NodeId,
        input: &mut &'a [u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        match self.special(component) {
            Some(Special::BlockPredicates) => self.block_predicates(walk, root, input, level),
            Some(Special::Consumable) => self.consumable(walk, root, input, level),
            None => walk.value(root, input, level, self),
        }
    }

    fn walked(&mut self, entry: PatchEntry<'a>) -> Result<Patch, ShapeError> {
        self.core.walked(entry)
    }

    fn saved(&mut self, node: NodeId, nbt: Token<'a>) -> Result<(), ShapeError> {
        let remaps = self.core.remaps();
        let Some((place, root)) = SavedPlace::of(remaps.from.stacks, remaps.to.stacks, node) else {
            return Ok(());
        };
        let mut tag = self.core.saved_tag(nbt)?;
        match (
            saved::walk(
                &saved::HOVERS,
                self.hop(),
                remaps.from,
                remaps.to,
                node,
                root,
                &mut tag,
            ),
            place,
            self.hop(),
        ) {
            (Ok(walked), ..) => {
                self.core.count(walked.lost);
                if walked.changed {
                    self.core.replace(nbt.at, nbt.rest, &tag)?;
                }
                Ok(())
            }
            (Err(_), SavedPlace::Lock, Direction::Down) => self.core.remove_later(nbt.at),
            (Err(error), ..) => Err(self.core.fail(TranslateError::from(error))),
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
