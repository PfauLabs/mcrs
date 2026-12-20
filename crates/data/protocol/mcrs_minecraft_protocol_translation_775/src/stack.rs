use alloc::vec::Vec;

use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_shape::CheckOnly;
use mcrs_minecraft_item_shape::Cut;
use mcrs_minecraft_item_shape::IdForm;
use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_item_shape::NodeId;
use mcrs_minecraft_item_shape::Patch;
use mcrs_minecraft_item_shape::Shape;
use mcrs_minecraft_item_shape::ShapeError;
use mcrs_minecraft_item_shape::Token;
use mcrs_minecraft_item_shape::WireCheck;
use mcrs_minecraft_item_shape::WireSink;
use mcrs_minecraft_item_stack_wire::scan_wire;

use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_translation_core::Domain;
use mcrs_minecraft_protocol_translation_core::Editor;
use mcrs_minecraft_protocol_translation_core::MALFORMED;
use mcrs_minecraft_protocol_translation_core::Malformed;
use mcrs_minecraft_protocol_translation_core::Part;
use mcrs_minecraft_protocol_translation_core::Registry;
use mcrs_minecraft_protocol_translation_core::Remap;
use mcrs_minecraft_protocol_translation_core::TranslateError;
use mcrs_minecraft_protocol_translation_core::ids::v775::play_clientbound as target;
use mcrs_minecraft_protocol_translation_core::ids::v775::play_serverbound as older_serverbound;
use mcrs_minecraft_protocol_translation_core::ids::v776::play_clientbound as source;
use mcrs_minecraft_protocol_translation_core::ids::v776::play_serverbound as newer_serverbound;
use mcrs_minecraft_protocol_translation_core::{HopContext, Records, SessionState};
use mcrs_minecraft_protocol_translation_stack::{
    ItemPacketIds, ItemPackets, creative_slot, item_packet,
};

use crate::body;
use crate::data::DEFAULT_PATCHES;
use mcrs_minecraft_item_shape::{SHAPES_775, SHAPES_776};
use mcrs_minecraft_protocol_translation_core::registry_ids::v775 as older;
use mcrs_minecraft_protocol_translation_core::registry_ids::v776 as newer;
use mcrs_minecraft_protocol_translation_stack::DefaultPatch;
use mcrs_minecraft_protocol_translation_stack::slot_display;
use mcrs_minecraft_protocol_translation_stack::{
    AdvancementPosition, StackForm, StackRules, StackSplice, Stacks, TagForm, splice_required,
    splice_stack,
};

const STACK_COMPONENTS_LEVEL: u32 = 2;
const ATTRIBUTE: &str = "minecraft:attribute";
const BLOCK_ENTITY_TYPE: &str = "minecraft:block_entity_type";

pub(crate) static RULES_775: StackRules = StackRules {
    stack: down,
    template: template_down,
    required: required_down,
    slot_display,
    component: |remaps, source| remaps.data_component_type.get(source),
    tags: TagForm::Name,
    advancement: AdvancementPosition::InDisplay,
    text: |e, field| body::HOVERS.text(e, field),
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
    item_packet(&RULES_775, &mut stacks, edits, scratch, id, body, out)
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

pub(crate) fn down(
    stacks: &mut Stacks<'_>,
    editor: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    let mut probe = editor.rest();
    scan_wire(&SHAPES_776, &mut probe, &mut |_, _| {}, &mut |_| {})
        .map_err(TranslateError::from)?;
    translate(Hop::Down, StackForm::Stack, stacks, editor)
}

pub(crate) fn template_down(
    stacks: &mut Stacks<'_>,
    editor: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    translate(Hop::Down, StackForm::Template, stacks, editor)
}

pub(crate) fn up(
    stacks: &mut Stacks<'_>,
    editor: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    let stack = editor.span(|editor| translate(Hop::Up, StackForm::Stack, stacks, editor))?;
    editor.check(&stack, whole_stack)
}

fn whole_stack(bytes: &[u8]) -> Result<(), TranslateError> {
    let mut rest = bytes;
    scan_wire(&SHAPES_776, &mut rest, &mut |_, _| {}, &mut |_| {}).map_err(TranslateError::from)?;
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
    splice_required(
        stacks,
        &DEFAULT_PATCHES,
        &SHAPES_776,
        editor,
        scratch,
        |core, input| {
            let mut splice = Splice::new(Hop::Down, core);
            SHAPES_776.patch(input, STACK_COMPONENTS_LEVEL, &mut splice)
        },
    )
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Hop {
    Down,
    Up,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Special {
    Attributes,
    BlockEntity,
    EntityNbt,
    Holder,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Section {
    Values,
    Removals,
}

#[derive(Clone, Copy)]
struct Count<'a> {
    mark: Part<'a, ()>,
    cuts: u32,
    section: Section,
}

#[derive(Clone, Copy)]
struct Held<'a> {
    rest: &'a [u8],
    empty: bool,
}

fn translate(
    hop: Hop,
    form: StackForm,
    stacks: &mut Stacks<'_>,
    editor: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    let (table, shapes): (&'static [DefaultPatch], _) = match hop {
        Hop::Down => (&DEFAULT_PATCHES, &SHAPES_776),
        Hop::Up => (&[], &SHAPES_775),
    };
    let mut rest = editor.rest();
    let mut core = StackSplice::new(stacks, table, editor, rest);
    splice_stack(&mut core, form, &mut rest, |core, input| {
        let mut splice = Splice::new(hop, core);
        shapes.patch(input, STACK_COMPONENTS_LEVEL, &mut splice)
    })?;
    editor.read_to(rest).map(drop)
}

struct Splice<'s, 'c, 'a, 'e> {
    core: &'s mut StackSplice<'c, 'a, 'e>,
    hop: Hop,
    dropped: Option<Token<'a>>,
    taken: Option<&'a [u8]>,
    cuts: u32,
    held: Option<Held<'a>>,
}

impl<'s, 'c, 'a, 'e> Splice<'s, 'c, 'a, 'e> {
    fn new(hop: Hop, core: &'s mut StackSplice<'c, 'a, 'e>) -> Self {
        Self {
            core,
            hop,
            dropped: None,
            taken: None,
            cuts: 0,
            held: None,
        }
    }

    fn registry(&mut self, name: &str) -> Result<Remap, ShapeError> {
        let items = self.core.remaps().item;
        let remap = Registry::named(name).and_then(|registry| {
            Remap::new(items.from(), items.to(), Domain::Registry(registry)).ok()
        });
        remap.ok_or_else(|| self.core.fail(TranslateError::Internal))
    }

    fn special(&self, component: ComponentType) -> Option<Special> {
        let id = component.0;
        match self.hop {
            Hop::Down if id == newer::data_component_type::ATTRIBUTE_MODIFIERS => {
                Some(Special::Attributes)
            }
            Hop::Down if id == newer::data_component_type::BLOCK_ENTITY_DATA => {
                Some(Special::BlockEntity)
            }
            Hop::Down
                if id == newer::data_component_type::ENTITY_DATA
                    || id == newer::data_component_type::BUCKET_ENTITY_DATA =>
            {
                Some(Special::EntityNbt)
            }
            Hop::Down
                if id == newer::data_component_type::USE_REMAINDER
                    || id == newer::data_component_type::CHARGED_PROJECTILES
                    || id == newer::data_component_type::BUNDLE_CONTENTS
                    || id == newer::data_component_type::CONTAINER =>
            {
                Some(Special::Holder)
            }
            Hop::Up if id == older::data_component_type::BLOCK_ENTITY_DATA => {
                Some(Special::BlockEntity)
            }
            Hop::Down | Hop::Up => None,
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
        let attributes = self.registry(ATTRIBUTE)?;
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
        self.core.recount(count, kept)
    }

    fn block_entity(
        &mut self,
        walk: WireCheck<'_>,
        root: NodeId,
        input: &mut &'a [u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        let types = self.registry(BLOCK_ENTITY_TYPE)?;
        let mut peek = *input;
        let id = VarInt::decode(&mut peek)
            .map_err(|_| self.core.fail(MALFORMED))?
            .0;
        let known = u32::try_from(id)
            .ok()
            .and_then(|id| types.get(id))
            .is_some();
        if known {
            return match self.hop {
                Hop::Down => self.rewrite_nbt(walk, root, input, level),
                Hop::Up => walk.value(root, input, level, self),
            };
        }
        let Some(start) = self.taken else {
            return Err(self.core.fail(TranslateError::Internal));
        };
        walk.value(root, input, level, &mut CheckOnly)?;
        self.core.remove(start, input)?;
        self.cuts = self.cuts.saturating_add(1);
        self.core.count(1);
        Ok(())
    }

    fn rewrite_nbt(
        &mut self,
        walk: WireCheck<'_>,
        root: NodeId,
        input: &mut &'a [u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        let mut dropped = 0;
        self.core
            .rewrite_nbt(walk, root, input, level, |compound| {
                dropped = body::compound_keys(compound);
            })?;
        self.core.count(dropped);
        Ok(())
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
            Some(Special::Attributes) => self.attributes(walk, root, input, level),
            Some(Special::BlockEntity) => self.block_entity(walk, root, input, level),
            Some(Special::Holder) => {
                self.core
                    .holder(walk, root, input, level, |core, input, level| {
                        SHAPES_776.patch(input, level, &mut Splice::new(Hop::Down, core))
                    })
            }
            Some(Special::EntityNbt) => self.rewrite_nbt(walk, root, input, level),
            None => walk.value(root, input, level, self),
        }
    }

    fn hold(&mut self, count: Token<'a>) -> Result<Count<'a>, ShapeError> {
        let mut listed = count.at;
        let empty = VarInt::decode(&mut listed)
            .map_err(|_| self.core.fail(MALFORMED))?
            .0
            == 0;
        let section = match self.held {
            Some(held) if !held.empty && core::ptr::eq(held.rest, count.at) => Section::Removals,
            _ => Section::Values,
        };
        self.held = Some(Held {
            rest: count.rest,
            empty,
        });
        let mark = self.core.hold(count)?;
        Ok(Count {
            mark,
            cuts: self.cuts,
            section,
        })
    }

    fn recount(&mut self, count: Count<'a>, kept: u32) -> Result<(), ShapeError> {
        let kept = match count.section {
            Section::Removals => kept,
            Section::Values => {
                let own = self.cuts.saturating_sub(count.cuts);
                self.cuts = count.cuts;
                kept.checked_sub(own)
                    .ok_or_else(|| self.core.fail(TranslateError::Internal))?
            }
        };
        self.core.recount(count.mark, kept)
    }

    fn cut(&mut self, from: &'a [u8], to: &'a [u8], _kind: Cut) -> Result<(), ShapeError> {
        let marker = self
            .dropped
            .take()
            .is_some_and(|id| core::ptr::eq(id.at, from) && core::ptr::eq(id.rest, to));
        if !marker {
            self.core.count(1);
        }
        self.core.remove(from, to)
    }

    fn text(&mut self, token: Token<'a>) -> Result<(), ShapeError> {
        match self.hop {
            Hop::Down => self
                .core
                .text(token, |e, field| body::HOVERS.text(e, field)),
            Hop::Up => Ok(()),
        }
    }
}
