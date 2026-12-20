use alloc::vec::Vec;

use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_shape::Cut;
use mcrs_minecraft_item_shape::Field;
use mcrs_minecraft_item_shape::IdForm;
use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_item_shape::NodeId;
use mcrs_minecraft_item_shape::Patch;
use mcrs_minecraft_item_shape::PatchEntry;
use mcrs_minecraft_item_shape::SHAPES_773;
use mcrs_minecraft_item_shape::SHAPES_774;
use mcrs_minecraft_item_shape::SavedPlace;
use mcrs_minecraft_item_shape::Shape;
use mcrs_minecraft_item_shape::ShapeError;
use mcrs_minecraft_item_shape::Token;
use mcrs_minecraft_item_shape::WireCheck;
use mcrs_minecraft_item_shape::WireSink;
use mcrs_minecraft_item_stack_wire::scan_wire;
use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_translation_core::Editor;
use mcrs_minecraft_protocol_translation_core::Malformed;
use mcrs_minecraft_protocol_translation_core::Part;
use mcrs_minecraft_protocol_translation_core::TranslateError;
use mcrs_minecraft_protocol_translation_core::ids::v773::play_clientbound as target;
use mcrs_minecraft_protocol_translation_core::ids::v773::play_serverbound as older_serverbound;
use mcrs_minecraft_protocol_translation_core::ids::v774::play_clientbound as source;
use mcrs_minecraft_protocol_translation_core::ids::v774::play_serverbound as newer_serverbound;
use mcrs_minecraft_protocol_translation_core::{HopContext, Records, SessionState};
use mcrs_minecraft_protocol_translation_stack::slot_display_774;
use mcrs_minecraft_protocol_translation_stack::{
    AdvancementPosition, StackForm, StackRules, StackSplice, Stacks, TagForm, splice_required,
    splice_stack,
};
use mcrs_minecraft_protocol_translation_stack::{
    ItemPacketIds, ItemPackets, creative_slot, item_packet,
};

use crate::data::REMOVED_DEFAULTS;
use crate::saved::{self, Hop};
use mcrs_minecraft_protocol_translation_core::registry_ids::v773 as older;
use mcrs_minecraft_protocol_translation_core::registry_ids::v774 as newer;

const STACK_COMPONENTS_LEVEL: u32 = 2;
const TYPED: u8 = 1;
const PREDICATES: &str = "predicates";
const ANIMATION: &str = "animation";
const SPEAR: i32 = 11;
const OLDER_SPEAR: i32 = 5;

pub static RULES_773: StackRules = StackRules {
    stack: down,
    template: template_down,
    required: required_down,
    slot_display: slot_display_774,
    component: |remaps, source| remaps.data_component_type.get(source),
    tags: TagForm::Name,
    advancement: AdvancementPosition::InDisplay,
    text: |e, field| saved::HOVERS.text(e, field),
    items: ItemPackets {
        source: ItemPacketIds {
            set_cursor_item: source::SET_CURSOR_ITEM,
            set_player_inventory: source::SET_PLAYER_INVENTORY,
            set_equipment: source::SET_EQUIPMENT,
            container_set_content: source::CONTAINER_SET_CONTENT,
            container_set_slot: source::CONTAINER_SET_SLOT,
            merchant_offers: source::MERCHANT_OFFERS,
            update_recipes: source::UPDATE_RECIPES,
            recipe_book_add: source::RECIPE_BOOK_ADD,
            place_ghost_recipe: source::PLACE_GHOST_RECIPE,
            update_advancements: source::UPDATE_ADVANCEMENTS,
        },
        target: ItemPacketIds {
            set_cursor_item: target::SET_CURSOR_ITEM,
            set_player_inventory: target::SET_PLAYER_INVENTORY,
            set_equipment: target::SET_EQUIPMENT,
            container_set_content: target::CONTAINER_SET_CONTENT,
            container_set_slot: target::CONTAINER_SET_SLOT,
            merchant_offers: target::MERCHANT_OFFERS,
            update_recipes: target::UPDATE_RECIPES,
            recipe_book_add: target::RECIPE_BOOK_ADD,
            place_ghost_recipe: target::PLACE_GHOST_RECIPE,
            update_advancements: target::UPDATE_ADVANCEMENTS,
        },
    },
};

pub(crate) fn item_packets(
    hop: &HopContext,
    session: &mut SessionState,
    id: i32,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    let mut stacks = Stacks::new(
        &hop.down,
        &session.writer_facts.get().holder_ids,
        &mut session.counters.degraded,
    );
    let (edits, scratch) = (&mut session.edits, &mut session.scratch);
    item_packet(&RULES_773, &mut stacks, edits, scratch, id, body, out)
}

pub(crate) fn container_click(
    hop: &HopContext,
    session: &mut SessionState,
    id: i32,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    if id != older_serverbound::CONTAINER_CLICK {
        return Ok(false);
    }
    mcrs_minecraft_protocol_translation_rules::container_click(
        &hop.up,
        &mut session.edits,
        newer_serverbound::CONTAINER_CLICK,
        body,
        out,
    )
    .map(|()| true)
}

pub(crate) fn creative_mode_slot(
    hop: &HopContext,
    session: &mut SessionState,
    id: i32,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    if id != older_serverbound::SET_CREATIVE_MODE_SLOT {
        return Ok(false);
    }
    let mut stacks = Stacks::new(&hop.up, &[], &mut session.counters.pruned);
    let edits = &mut session.edits;
    let target = newer_serverbound::SET_CREATIVE_MODE_SLOT;
    creative_slot(&mut stacks, edits, target, body, out, up)?;
    Ok(true)
}

pub fn down(stacks: &mut Stacks<'_>, editor: &mut Editor<'_, '_>) -> Result<(), TranslateError> {
    let mut probe = editor.rest();
    scan_wire(&SHAPES_774, &mut probe, &mut |_, _| {}, &mut |_| {})
        .map_err(TranslateError::from)?;
    translate(Hop::Down, StackForm::Stack, stacks, editor)
}

pub fn template_down(
    stacks: &mut Stacks<'_>,
    editor: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    translate(Hop::Down, StackForm::Template, stacks, editor)
}

pub fn up(stacks: &mut Stacks<'_>, editor: &mut Editor<'_, '_>) -> Result<(), TranslateError> {
    let stack = editor.span(|editor| translate(Hop::Up, StackForm::Stack, stacks, editor))?;
    editor.check(&stack, whole_stack)
}

fn whole_stack(bytes: &[u8]) -> Result<(), TranslateError> {
    let mut rest = bytes;
    scan_wire(&SHAPES_774, &mut rest, &mut |_, _| {}, &mut |_| {}).map_err(TranslateError::from)?;
    if rest.is_empty() {
        Ok(())
    } else {
        Err(TranslateError::Malformed(Malformed::Stack))
    }
}

fn required_down(
    stacks: &mut Stacks<'_>,
    editor: &mut Editor<'_, '_>,
    scratch: &mut Vec<u8>,
) -> Result<(), TranslateError> {
    splice_required(stacks, &[], &SHAPES_774, editor, scratch, |core, input| {
        SHAPES_774.patch(
            input,
            STACK_COMPONENTS_LEVEL,
            &mut Splice::new(Hop::Down, core),
        )?;
        core.settled()
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Special {
    BlockPredicates,
    Consumable,
}

fn translate(
    hop: Hop,
    form: StackForm,
    stacks: &mut Stacks<'_>,
    editor: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    let shapes = match hop {
        Hop::Down => &SHAPES_774,
        Hop::Up => &SHAPES_773,
    };
    let mut rest = editor.rest();
    let mut core = StackSplice::new(stacks, &[], editor, rest);
    splice_stack(&mut core, form, &mut rest, |core, input| {
        shapes.patch(input, STACK_COMPONENTS_LEVEL, &mut Splice::new(hop, core))?;
        core.settled()
    })?;
    editor.read_to(rest).map(drop)
}

fn special(hop: Hop, component: ComponentType) -> Option<Special> {
    let id = component.0;
    let (place, destroy, consumable) = match hop {
        Hop::Down => (
            newer::data_component_type::CAN_PLACE_ON,
            newer::data_component_type::CAN_BREAK,
            Some(newer::data_component_type::CONSUMABLE),
        ),
        Hop::Up => (
            older::data_component_type::CAN_PLACE_ON,
            older::data_component_type::CAN_BREAK,
            None,
        ),
    };
    if id == place || id == destroy {
        Some(Special::BlockPredicates)
    } else if consumable == Some(id) {
        Some(Special::Consumable)
    } else {
        None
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
    hop: Hop,
    dropped: Option<Token<'a>>,
    block_predicate: bool,
}

impl<'s, 'c, 'a, 'e> Splice<'s, 'c, 'a, 'e> {
    fn new(hop: Hop, core: &'s mut StackSplice<'c, 'a, 'e>) -> Self {
        Self {
            core,
            hop,
            dropped: None,
            block_predicate: false,
        }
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
        match self.hop {
            Hop::Down => {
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
            Hop::Up => {
                let at = self.core.field(token.at, token.at)?;
                self.core.insert(&at, &TYPED)
            }
        }
    }
}

impl<'a> WireSink<'a> for Splice<'_, '_, 'a, '_> {
    type Mark = Part<'a, ()>;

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
        let Ok(source) = u32::try_from(raw) else {
            return Ok(Patch::Keep(raw));
        };
        let components = &self.core.remaps().data_component_type;
        let Some(target) = components.get(source) else {
            if self.hop == Hop::Up {
                return Err(self.core.fail(TranslateError::MissingMapping {
                    domain: components.domain(),
                    id: source,
                }));
            }
            self.dropped = Some(token);
            return Ok(Patch::Drop(raw));
        };
        if self.hop == Hop::Down {
            self.core.mention(target);
        }
        self.core.retarget(source, target, token)?;
        Ok(Patch::Keep(raw))
    }

    fn takes(&self, component: ComponentType) -> bool {
        special(self.hop, component).is_some()
    }

    fn value(
        &mut self,
        walk: WireCheck<'_>,
        component: ComponentType,
        root: NodeId,
        input: &mut &'a [u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        match special(self.hop, component) {
            Some(Special::BlockPredicates) => self.block_predicates(walk, root, input, level),
            Some(Special::Consumable) => self.consumable(walk, root, input, level),
            None => walk.value(root, input, level, self),
        }
    }

    fn walked(&mut self, entry: PatchEntry<'a>) -> Result<Patch, ShapeError> {
        self.core.walked(entry)
    }

    fn saved(&mut self, node: NodeId, nbt: Token<'a>) -> Result<(), ShapeError> {
        let (input, walk) = saved::tables(self.hop);
        let Some((place, root)) = SavedPlace::of(input, walk, node) else {
            return Ok(());
        };
        let mut tag = self.core.saved_tag(nbt)?;
        match (
            saved::walk(&saved::HOVERS, self.hop, node, root, &mut tag),
            place,
            self.hop,
        ) {
            (Ok(walked), ..) => {
                self.core.count(walked.lost);
                if walked.changed {
                    self.core.replace(nbt.at, nbt.rest, &tag)?;
                }
                Ok(())
            }
            (Err(_), SavedPlace::Lock, Hop::Down) => self.core.remove_later(nbt.at),
            (Err(error), ..) => Err(self.core.fail(TranslateError::from(error))),
        }
    }

    fn hold(&mut self, count: Token<'a>) -> Result<Part<'a, ()>, ShapeError> {
        self.core.hold(count)
    }

    fn recount(&mut self, mark: Part<'a, ()>, kept: u32) -> Result<(), ShapeError> {
        self.core.recount(mark, kept)
    }

    fn cut(&mut self, from: &'a [u8], to: &'a [u8], kind: Cut) -> Result<(), ShapeError> {
        let marker = self
            .dropped
            .take()
            .is_some_and(|id| core::ptr::eq(id.at, from) && core::ptr::eq(id.rest, to));
        let counted = match kind {
            Cut::Removal(ComponentType(component)) => {
                self.hop == Hop::Down && self.core.has_default(&REMOVED_DEFAULTS, component)
            }
            Cut::Entry | Cut::Value => !marker,
        };
        if counted {
            self.core.count(1);
        }
        self.core.remove(from, to)
    }

    fn text(&mut self, token: Token<'a>) -> Result<(), ShapeError> {
        match self.hop {
            Hop::Down => self
                .core
                .text(token, |e, field| saved::HOVERS.text(e, field)),
            Hop::Up => Ok(()),
        }
    }
}
