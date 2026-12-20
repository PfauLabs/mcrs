use alloc::string::ToString;
use alloc::vec::Vec;

use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_shape::{
    Cut, IdForm, NameTable, NodeId, Patch, PatchEntry, SHAPES_772, SHAPES_773, SavedPlace,
    ShapeError, Token, WireCheck, WireSink,
};
use mcrs_minecraft_item_stack_wire::scan_wire;
use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol::nbt::{split_wire_below, without_nbt_budget};
use mcrs_minecraft_protocol::{Decode, RawBytes, VarInt};
use mcrs_minecraft_protocol_translation_core::ids::v772::play_clientbound as target;
use mcrs_minecraft_protocol_translation_core::ids::v772::play_serverbound as older_serverbound;
use mcrs_minecraft_protocol_translation_core::ids::v773::play_clientbound as source;
use mcrs_minecraft_protocol_translation_core::ids::v773::play_serverbound as newer_serverbound;
use mcrs_minecraft_protocol_translation_core::{Editor, Malformed, Part, TranslateError};
use mcrs_minecraft_protocol_translation_core::{HopContext, Records, SessionState};
use mcrs_minecraft_protocol_translation_stack::slot_display_774;
use mcrs_minecraft_protocol_translation_stack::{
    AdvancementPosition, StackForm, StackRules, StackSplice, Stacks, TagForm, splice_required,
    splice_stack,
};
use mcrs_minecraft_protocol_translation_stack::{
    ItemPacketIds, ItemPackets, creative_slot, item_packet,
};

use crate::body;
use crate::profile;
use crate::saved::{self, HOVERS, Hop};
use mcrs_minecraft_protocol_translation_core::registry_ids::v773 as newer;

const STACK_COMPONENTS_LEVEL: u32 = 2;
const NBT_COMPOUND: u8 = 10;
const ID: &str = "id";
const ABSENT_SKIN: [u8; 4] = [0; 4];
const FULL: bool = true;
const PARTIAL: bool = false;
const OCCUPANT_NBT_DEPTH: u32 = 2;

pub static RULES_772: StackRules = StackRules {
    stack: down,
    template: template_down,
    required: required_down,
    slot_display: slot_display_774,
    component: |remaps, source| remaps.data_component_type.get(source),
    tags: TagForm::Name,
    advancement: AdvancementPosition::InDisplay,
    text: |e, field| HOVERS.text(e, field),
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
    item_packet(&RULES_772, &mut stacks, edits, scratch, id, body, out)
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
    scan_wire(&SHAPES_773, &mut probe, &mut |_, _| {}, &mut |_| {})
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
    scan_wire(&SHAPES_773, &mut rest, &mut |_, _| {}, &mut |_| {}).map_err(TranslateError::from)?;
    if rest.is_empty() {
        Ok(())
    } else {
        Err(malformed())
    }
}

fn malformed() -> TranslateError {
    TranslateError::Malformed(Malformed::Stack)
}

fn required_down(
    stacks: &mut Stacks<'_>,
    editor: &mut Editor<'_, '_>,
    scratch: &mut Vec<u8>,
) -> Result<(), TranslateError> {
    splice_required(stacks, &[], &SHAPES_773, editor, scratch, |core, input| {
        SHAPES_773.patch(
            input,
            STACK_COMPONENTS_LEVEL,
            &mut Splice::new(Hop::Down, core),
        )?;
        core.settled()
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Special {
    TypedData(&'static [&'static str]),
    Bees,
    Profile,
}

fn translate(
    hop: Hop,
    form: StackForm,
    stacks: &mut Stacks<'_>,
    editor: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    let shapes = match hop {
        Hop::Down => &SHAPES_773,
        Hop::Up => &SHAPES_772,
    };
    let mut rest = editor.rest();
    let mut core = StackSplice::new(stacks, &[], editor, rest);
    splice_stack(&mut core, form, &mut rest, |core, input| {
        shapes.patch(input, STACK_COMPONENTS_LEVEL, &mut Splice::new(hop, core))?;
        core.settled()
    })?;
    editor.read_to(rest).map(drop)
}

fn special(component: ComponentType) -> Option<Special> {
    match component.0 {
        newer::data_component_type::ENTITY_DATA => {
            Some(Special::TypedData(&newer::entity_type::KEYS))
        }
        newer::data_component_type::BLOCK_ENTITY_DATA => {
            Some(Special::TypedData(&newer::block_entity_type::KEYS))
        }
        newer::data_component_type::BEES => Some(Special::Bees),
        newer::data_component_type::PROFILE => Some(Special::Profile),
        _ => None,
    }
}

fn compound(span: &[u8]) -> Option<NbtCompound> {
    if span.first() != Some(&NBT_COMPOUND) {
        return None;
    }
    without_nbt_budget(|| NbtCompound::decode(&mut &*span)).ok()
}

fn type_id(compound: &NbtCompound, keys: &[&str]) -> Option<i32> {
    let key = compound
        .child_tags
        .iter()
        .find_map(|(name, tag)| match tag {
            NbtTag::String(key) if name == ID => Some(key.as_str()),
            _ => None,
        })?;
    let index = keys.iter().position(|known| body::same_key(known, key))?;
    i32::try_from(index).ok()
}

struct Splice<'s, 'c, 'a, 'e> {
    core: &'s mut StackSplice<'c, 'a, 'e>,
    hop: Hop,
}

impl<'s, 'c, 'a, 'e> Splice<'s, 'c, 'a, 'e> {
    fn new(hop: Hop, core: &'s mut StackSplice<'c, 'a, 'e>) -> Self {
        Self { core, hop }
    }

    fn saved_walk(&mut self, node: NodeId, nbt: Token<'a>) -> Result<(), ShapeError> {
        if saved::debug_stick_node(self.hop, node) {
            let mut tag = self.core.saved_tag(nbt)?;
            let walked = saved::debug_stick(self.hop, &mut tag);
            return self.walked_saved(nbt, &tag, &walked);
        }
        let tables = saved::tables(self.hop);
        let Some((place, root)) = SavedPlace::of(tables.input, tables.output, node) else {
            return Ok(());
        };
        let mut tag = self.core.saved_tag(nbt)?;
        match (saved::walk(&HOVERS, self.hop, root, &mut tag), place) {
            (Ok(walked), _) => self.walked_saved(nbt, &tag, &walked),
            (Err(_), SavedPlace::Lock) => self.core.remove_later(nbt.at),
            (Err(error), SavedPlace::Predicate) => Err(self.core.fail(TranslateError::from(error))),
        }
    }

    fn walked_saved(
        &mut self,
        nbt: Token<'a>,
        tag: &NbtTag,
        walked: &saved::Walked,
    ) -> Result<(), ShapeError> {
        self.core.count(walked.lost);
        if walked.changed {
            self.core.replace(nbt.at, nbt.rest, tag)?;
        }
        Ok(())
    }

    fn typed_down(
        &mut self,
        keys: &[&str],
        input: &mut &'a [u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        let at = *input;
        let compound = self.keyed_compound(keys, input, level.saturating_sub(1))?;
        self.core.replace(at, input, &compound).map(drop)
    }

    fn keyed_compound(
        &mut self,
        keys: &[&str],
        input: &mut &'a [u8],
        nbt_level: u32,
    ) -> Result<NbtCompound, ShapeError> {
        let id = self.var_int(input)?;
        let key = usize::try_from(id)
            .ok()
            .and_then(|index| keys.get(index))
            .ok_or_else(|| self.core.fail(malformed()))?;
        let span = split_wire_below(input, nbt_level).map_err(|_| self.core.fail(malformed()))?;
        let mut compound = compound(span).ok_or_else(|| self.core.fail(malformed()))?;
        compound.put_string(ID, key.to_string());
        Ok(compound)
    }

    fn var_int(&mut self, input: &mut &'a [u8]) -> Result<i32, ShapeError> {
        VarInt::decode(input)
            .map(|value| value.0)
            .map_err(|_| self.core.fail(malformed()))
    }

    fn occupants(&mut self, input: &mut &'a [u8]) -> Result<usize, ShapeError> {
        let count = self.var_int(input)?;
        usize::try_from(count).map_err(|_| self.core.fail(malformed()))
    }

    fn bees_down(&mut self, input: &mut &'a [u8], level: u32) -> Result<(), ShapeError> {
        let at = *input;
        let nbt_level = level.saturating_sub(OCCUPANT_NBT_DEPTH);
        let mut occupants = Vec::new();
        for _ in 0..self.occupants(input)? {
            let compound = self.keyed_compound(&newer::entity_type::KEYS, input, nbt_level)?;
            let ticks_in_hive = VarInt(self.var_int(input)?);
            let min_ticks_in_hive = VarInt(self.var_int(input)?);
            occupants.push((compound, ticks_in_hive, min_ticks_in_hive));
        }
        self.core.replace(at, input, &occupants).map(drop)
    }

    fn bees_up(&mut self, input: &mut &'a [u8], level: u32) -> Result<(), ShapeError> {
        let at = *input;
        let nbt_level = level.saturating_sub(OCCUPANT_NBT_DEPTH);
        let mut occupants = Vec::new();
        let mut pruned = 0u64;
        for _ in 0..self.occupants(input)? {
            let span =
                split_wire_below(input, nbt_level).map_err(|_| self.core.fail(malformed()))?;
            let ticks_in_hive = VarInt(self.var_int(input)?);
            let min_ticks_in_hive = VarInt(self.var_int(input)?);
            let typed = compound(span).and_then(|compound| {
                type_id(&compound, &newer::entity_type::KEYS).map(|id| (id, compound))
            });
            let Some((id, mut compound)) = typed else {
                pruned = pruned.saturating_add(1);
                continue;
            };
            compound.child_tags.retain(|(name, _)| name != ID);
            occupants.push((VarInt(id), compound, ticks_in_hive, min_ticks_in_hive));
        }
        self.core.count(pruned);
        self.core.replace(at, input, &occupants).map(drop)
    }

    fn typed_up(
        &mut self,
        keys: &[&str],
        input: &mut &'a [u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        let at = *input;
        let span = split_wire_below(input, level.saturating_sub(1))
            .map_err(|_| self.core.fail(malformed()))?;
        let typed =
            compound(span).and_then(|compound| type_id(&compound, keys).map(|id| (id, compound)));
        let Some((id, mut compound)) = typed else {
            return self.core.remove_later(at);
        };
        compound.child_tags.retain(|(name, _)| name != ID);
        self.core
            .replace(at, input, &(VarInt(id), &compound))
            .map(drop)
    }

    fn profile_down(&mut self, input: &mut &'a [u8], level: u32) -> Result<(), ShapeError> {
        let at = *input;
        SHAPES_773.check(
            ComponentType(newer::data_component_type::PROFILE),
            input,
            level,
        )?;
        let mut fields = at;
        let read = profile::read_773(&mut fields).map_err(|error| self.core.fail(error))?;
        let skin = fields
            .len()
            .checked_sub(input.len())
            .and_then(|len| fields.get(..len))
            .ok_or_else(|| self.core.fail(TranslateError::Internal))?;
        if skin != ABSENT_SKIN {
            self.core.count(1);
        }
        self.core
            .replace(
                at,
                input,
                &(read.name, read.uuid, RawBytes(read.properties)),
            )
            .map(drop)
    }

    fn profile_up(&mut self, input: &mut &'a [u8], level: u32) -> Result<(), ShapeError> {
        let at = *input;
        SHAPES_772.check(
            ComponentType(newer::data_component_type::PROFILE),
            input,
            level,
        )?;
        let mut fields = at;
        let read = profile::read_772(&mut fields).map_err(|error| self.core.fail(error))?;
        let properties = RawBytes(read.properties);
        match (read.name, read.uuid) {
            (Some(name), Some(uuid)) => {
                self.core
                    .replace(at, input, &((FULL, uuid, name), properties, ABSENT_SKIN))
            }
            (name, uuid) => {
                self.core
                    .replace(at, input, &((PARTIAL, name, uuid), properties, ABSENT_SKIN))
            }
        }
        .map(drop)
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
            self.core.count(1);
            return Ok(Patch::Drop(raw));
        };
        self.core.retarget(source, target, token)?;
        Ok(Patch::Keep(raw))
    }

    fn takes(&self, component: ComponentType) -> bool {
        special(component).is_some()
    }

    fn value(
        &mut self,
        walk: WireCheck<'_>,
        component: ComponentType,
        root: NodeId,
        input: &mut &'a [u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        match (special(component), self.hop) {
            (Some(Special::TypedData(keys)), Hop::Down) => self.typed_down(keys, input, level),
            (Some(Special::TypedData(keys)), Hop::Up) => self.typed_up(keys, input, level),
            (Some(Special::Bees), Hop::Down) => self.bees_down(input, level),
            (Some(Special::Bees), Hop::Up) => self.bees_up(input, level),
            (Some(Special::Profile), Hop::Down) => self.profile_down(input, level),
            (Some(Special::Profile), Hop::Up) => self.profile_up(input, level),
            (None, _) => walk.value(root, input, level, self),
        }
    }

    fn walked(&mut self, entry: PatchEntry<'a>) -> Result<Patch, ShapeError> {
        self.core.walked(entry)
    }

    fn saved(&mut self, node: NodeId, nbt: Token<'a>) -> Result<(), ShapeError> {
        self.saved_walk(node, nbt)
    }

    fn hold(&mut self, count: Token<'a>) -> Result<Part<'a, ()>, ShapeError> {
        self.core.hold(count)
    }

    fn recount(&mut self, mark: Part<'a, ()>, kept: u32) -> Result<(), ShapeError> {
        self.core.recount(mark, kept)
    }

    fn cut(&mut self, from: &'a [u8], to: &'a [u8], _kind: Cut) -> Result<(), ShapeError> {
        self.core.remove(from, to)
    }

    fn text(&mut self, token: Token<'a>) -> Result<(), ShapeError> {
        match self.hop {
            Hop::Down => self.core.text(token, |e, field| HOVERS.text(e, field)),
            Hop::Up => Ok(()),
        }
    }
}
