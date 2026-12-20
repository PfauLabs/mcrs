use alloc::vec::Vec;

use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_shape::CheckOnly;
use mcrs_minecraft_item_shape::Cut;
use mcrs_minecraft_item_shape::EmptyStack;
use mcrs_minecraft_item_shape::Field;
use mcrs_minecraft_item_shape::IdForm;
use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_item_shape::NodeId;
use mcrs_minecraft_item_shape::Patch;
use mcrs_minecraft_item_shape::SHAPES_774;
use mcrs_minecraft_item_shape::SHAPES_775;
use mcrs_minecraft_item_shape::Shape;
use mcrs_minecraft_item_shape::ShapeError;
use mcrs_minecraft_item_shape::Token;
use mcrs_minecraft_item_shape::WireCheck;
use mcrs_minecraft_item_shape::WireSink;
use mcrs_minecraft_item_stack_wire::scan_wire;
use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_translation_core::BudgetKind;
use mcrs_minecraft_protocol_translation_core::Editor;
use mcrs_minecraft_protocol_translation_core::MALFORMED;
use mcrs_minecraft_protocol_translation_core::Malformed;
use mcrs_minecraft_protocol_translation_core::Part;
use mcrs_minecraft_protocol_translation_core::RegistryKeys;
use mcrs_minecraft_protocol_translation_core::TranslateError;
use mcrs_minecraft_protocol_translation_core::ids::v774::play_clientbound as target;
use mcrs_minecraft_protocol_translation_core::ids::v774::play_serverbound as older_serverbound;
use mcrs_minecraft_protocol_translation_core::ids::v775::play_clientbound as source;
use mcrs_minecraft_protocol_translation_core::ids::v775::play_serverbound as newer_serverbound;
use mcrs_minecraft_protocol_translation_core::{HopContext, Records, SessionState};
use mcrs_minecraft_protocol_translation_stack::{
    AdvancementPosition, StackForm, StackRules, StackSplice, Stacks, TagForm, splice_required,
    splice_stack,
};
use mcrs_minecraft_protocol_translation_stack::{
    ItemPacketIds, ItemPackets, creative_slot, item_packet,
};

use crate::body;
use crate::data::REMOVED_DEFAULTS;
use mcrs_minecraft_protocol_translation_core::registry_ids::v774 as older;
use mcrs_minecraft_protocol_translation_core::registry_ids::v774::data_component_type::POTION_CONTENTS;
use mcrs_minecraft_protocol_translation_core::registry_ids::v775 as newer;

const STACK_COMPONENTS_LEVEL: u32 = 2;
const MAX_COUNT: i32 = 99;
const PRESENT: u8 = 1;
const TAG_SET: VarInt = VarInt(0);
const BYPASSED_BY: &str = "bypassed_by";
const JUKEBOX_SONG: &str = "minecraft:jukebox_song";
const INSTRUMENT: &str = "minecraft:instrument";
const TRIM_MATERIAL: &str = "minecraft:trim_material";

const EMPTY: i32 = 0;
const ANY_FUEL: i32 = 1;
const WITH_ANY_POTION: i32 = 2;
const ONLY_WITH_COMPONENT: i32 = 3;
const ITEM: i32 = 4;
const ITEM_STACK: i32 = 5;
const TAG: i32 = 6;
const DYED: i32 = 7;
const SMITHING_TRIM: i32 = 8;
const WITH_REMAINDER: i32 = 9;
const COMPOSITE: i32 = 10;

const OLDER_ITEM: i32 = 2;
const OLDER_ITEM_STACK: i32 = 3;
const OLDER_TAG: i32 = 4;
const OLDER_SMITHING_TRIM: i32 = 5;
const OLDER_WITH_REMAINDER: i32 = 6;
const OLDER_COMPOSITE: i32 = 7;

const ONE: VarInt = VarInt(1);
const NONE: VarInt = VarInt(0);
const ABSENT: [u8; 3] = [0; 3];

pub static RULES_774: StackRules = StackRules {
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
    item_packet(&RULES_774, &mut stacks, edits, scratch, id, body, out)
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
    let keys = &session.reader_facts.get().registry_keys;
    let mut stacks = Stacks::new(&hop.up, &[], &mut session.counters.pruned);
    let edits = &mut session.edits;
    let target = newer_serverbound::SET_CREATIVE_MODE_SLOT;
    creative_slot(&mut stacks, edits, target, body, out, |stacks, e| {
        up(stacks, e, keys)
    })?;
    Ok(true)
}

pub fn down(stacks: &mut Stacks<'_>, editor: &mut Editor<'_, '_>) -> Result<(), TranslateError> {
    let mut probe = editor.rest();
    scan_wire(&SHAPES_775, &mut probe, &mut |_, _| {}, &mut |_| {})
        .map_err(TranslateError::from)?;
    let mut count = editor.rest();
    let count = VarInt::decode(&mut count).map_err(|_| MALFORMED)?.0;
    if count > MAX_COUNT {
        return Err(TranslateError::Unsupported);
    }
    translate(Hop::Down, StackForm::Stack, stacks, editor, &[])
}

pub fn template_down(
    stacks: &mut Stacks<'_>,
    editor: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    let start = editor.rest();
    let mut input = start;
    VarInt::decode(&mut input).map_err(|_| MALFORMED)?;
    let count_at = input;
    let count = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
    if !(1..=MAX_COUNT).contains(&count) {
        return Err(TranslateError::Unsupported);
    }
    let item = editor.between(start, start)?;
    editor.insert(&item, &VarInt(count))?;
    let field = editor.between(count_at, input)?;
    editor.remove(&field)?;
    translate(Hop::Down, StackForm::Template, stacks, editor, &[])
}

pub fn up(
    stacks: &mut Stacks<'_>,
    editor: &mut Editor<'_, '_>,
    keys: &[RegistryKeys],
) -> Result<(), TranslateError> {
    let mut count = editor.rest();
    let count = VarInt::decode(&mut count)
        .map_err(|_| TranslateError::Malformed(Malformed::Stack))?
        .0;
    if !(0..=MAX_COUNT).contains(&count) {
        return Err(TranslateError::Malformed(Malformed::Stack));
    }
    let stack = editor.span(|editor| translate(Hop::Up, StackForm::Stack, stacks, editor, keys))?;
    editor.check(&stack, whole_stack)
}

fn whole_stack(bytes: &[u8]) -> Result<(), TranslateError> {
    let mut rest = bytes;
    scan_wire(&SHAPES_775, &mut rest, &mut |_, _| {}, &mut |_| {}).map_err(TranslateError::from)?;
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
    splice_required(stacks, &[], &SHAPES_775, editor, scratch, |core, input| {
        let mut splice = Splice::new(Hop::Down, core, &[]);
        SHAPES_775.patch(input, STACK_COMPONENTS_LEVEL, &mut splice)
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Hop {
    Down,
    Up,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Special {
    Holder,
    Reference(&'static str),
    DamageTypes,
    BlocksAttacks,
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

#[derive(Clone, Copy)]
struct Pending<'a> {
    source: u32,
    target: u32,
    token: Token<'a>,
}

fn translate(
    hop: Hop,
    form: StackForm,
    stacks: &mut Stacks<'_>,
    editor: &mut Editor<'_, '_>,
    keys: &[RegistryKeys],
) -> Result<(), TranslateError> {
    let shapes = match hop {
        Hop::Down => &SHAPES_775,
        Hop::Up => &SHAPES_774,
    };
    let mut rest = editor.rest();
    let mut core = StackSplice::new(stacks, &[], editor, rest);
    splice_stack(&mut core, form, &mut rest, |core, input| {
        let mut splice = Splice::new(hop, core, keys);
        shapes.patch(input, STACK_COMPONENTS_LEVEL, &mut splice)
    })?;
    editor.read_to(rest).map(drop)
}

fn special(hop: Hop, component: ComponentType) -> Option<Special> {
    let id = component.0;
    let (ids, holders) = match hop {
        Hop::Down => (
            [
                newer::data_component_type::JUKEBOX_PLAYABLE,
                newer::data_component_type::INSTRUMENT,
                newer::data_component_type::PROVIDES_TRIM_MATERIAL,
                newer::data_component_type::DAMAGE_RESISTANT,
                newer::data_component_type::BLOCKS_ATTACKS,
            ],
            [
                newer::data_component_type::USE_REMAINDER,
                newer::data_component_type::CHARGED_PROJECTILES,
                newer::data_component_type::BUNDLE_CONTENTS,
                newer::data_component_type::CONTAINER,
            ],
        ),
        Hop::Up => (
            [
                older::data_component_type::JUKEBOX_PLAYABLE,
                older::data_component_type::INSTRUMENT,
                older::data_component_type::PROVIDES_TRIM_MATERIAL,
                older::data_component_type::DAMAGE_RESISTANT,
                older::data_component_type::BLOCKS_ATTACKS,
            ],
            [
                older::data_component_type::USE_REMAINDER,
                older::data_component_type::CHARGED_PROJECTILES,
                older::data_component_type::BUNDLE_CONTENTS,
                older::data_component_type::CONTAINER,
            ],
        ),
    };
    if holders.contains(&id) {
        return Some(Special::Holder);
    }
    match ids {
        [jukebox, ..] if id == jukebox => Some(Special::Reference(JUKEBOX_SONG)),
        [_, instrument, ..] if id == instrument => Some(Special::Reference(INSTRUMENT)),
        [_, _, trim, ..] if id == trim => Some(Special::Reference(TRIM_MATERIAL)),
        [_, _, _, damage, _] if id == damage => Some(Special::DamageTypes),
        [_, _, _, _, blocks] if id == blocks => Some(Special::BlocksAttacks),
        _ => None,
    }
}

fn stack_var_int(input: &mut &[u8]) -> Result<i32, ShapeError> {
    VarInt::decode(input)
        .map(|value| value.0)
        .map_err(|_| ShapeError::Malformed)
}

fn holder_count(input: &mut &[u8]) -> Result<u32, ShapeError> {
    u32::try_from(stack_var_int(input)?).map_err(|_| ShapeError::Malformed)
}

struct Splice<'s, 'c, 'a, 'e, 'k> {
    core: &'s mut StackSplice<'c, 'a, 'e>,
    hop: Hop,
    keys: &'k [RegistryKeys],
    dropped: Option<Token<'a>>,
    pending: Option<Pending<'a>>,
    cuts: u32,
    held: Option<Held<'a>>,
}

impl<'s, 'c, 'a, 'e, 'k> Splice<'s, 'c, 'a, 'e, 'k> {
    fn new(hop: Hop, core: &'s mut StackSplice<'c, 'a, 'e>, keys: &'k [RegistryKeys]) -> Self {
        Self {
            core,
            hop,
            keys,
            dropped: None,
            pending: None,
            cuts: 0,
            held: None,
        }
    }

    fn retarget_pending(&mut self) -> Result<(), ShapeError> {
        match self.pending.take() {
            Some(pending) => self
                .core
                .retarget(pending.source, pending.target, pending.token),
            None => Ok(()),
        }
    }

    fn remove_component(
        &mut self,
        walk: WireCheck<'_>,
        root: NodeId,
        input: &mut &'a [u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        let Some(pending) = self.pending.take() else {
            return Err(self.core.fail(TranslateError::Internal));
        };
        walk.value(root, input, level, &mut CheckOnly)?;
        self.core.remove(pending.token.at, input)?;
        self.cuts = self.cuts.saturating_add(1);
        self.core.count(1);
        Ok(())
    }

    fn fields(
        &self,
        walk: WireCheck<'_>,
        root: NodeId,
    ) -> Result<(&'static [Field], usize), ShapeError> {
        let Some(Shape::Record { fields, .. }) = walk.node(root) else {
            return Err(ShapeError::Malformed);
        };
        let at = fields
            .iter()
            .position(|field| field.name == BYPASSED_BY)
            .ok_or(ShapeError::Malformed)?;
        Ok((fields, at))
    }

    fn damage_types(
        &mut self,
        walk: WireCheck<'_>,
        root: NodeId,
        input: &mut &'a [u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        let start = *input;
        let mut peek = start;
        let listed = stack_var_int(&mut peek)?;
        if self.hop == Hop::Down && listed != 0 {
            return self.remove_component(walk, root, input, level);
        }
        self.retarget_pending()?;
        walk.value(root, input, level, &mut CheckOnly)?;
        match self.hop {
            Hop::Down => self.core.remove(start, peek),
            Hop::Up => {
                let at = self.core.field(start, start)?;
                self.core.insert(&at, &TAG_SET)
            }
        }
    }

    fn blocks_attacks(
        &mut self,
        walk: WireCheck<'_>,
        root: NodeId,
        input: &mut &'a [u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        let (fields, at) = self.fields(walk, root)?;
        let head = fields.get(..at).ok_or(ShapeError::Malformed)?;
        let tail = fields
            .get(at.saturating_add(1)..)
            .ok_or(ShapeError::Malformed)?;
        if self.hop == Hop::Down {
            let mut peek = *input;
            walk.fields(head, &mut peek, level, &mut CheckOnly)?;
            let (present, mut rest) = peek.split_first().ok_or(ShapeError::UnexpectedEnd)?;
            if *present != 0 && stack_var_int(&mut rest)? != 0 {
                return self.remove_component(walk, root, input, level);
            }
        }
        self.retarget_pending()?;
        walk.fields(head, input, level, self)?;
        let (present, rest) = input.split_first().ok_or(ShapeError::UnexpectedEnd)?;
        *input = rest;
        if *present != 0 {
            let start = *input;
            if self.hop == Hop::Down {
                stack_var_int(input)?;
                self.core.remove(start, input)?;
            } else {
                let at = self.core.field(start, start)?;
                self.core.insert(&at, &TAG_SET)?;
            }
            <&[u8]>::decode(input).map_err(|_| ShapeError::Malformed)?;
        }
        walk.fields(tail, input, level, self)
    }

    fn reference(
        &mut self,
        walk: WireCheck<'_>,
        root: NodeId,
        input: &mut &'a [u8],
        level: u32,
        registry: &str,
    ) -> Result<(), ShapeError> {
        self.retarget_pending()?;
        let start = *input;
        if self.hop == Hop::Down {
            let at = self.core.field(start, start)?;
            self.core.insert(&at, &PRESENT)?;
            return walk.value(root, input, level, self);
        }
        let Some(Shape::Choice { cases, .. }) = walk.node(root) else {
            return Err(self.core.fail(TranslateError::Internal));
        };
        let Some(&[_, entry]) = cases
            .get(..2)
            .and_then(|cases| <&[NodeId; 2]>::try_from(cases).ok())
        else {
            return Err(self.core.fail(TranslateError::Internal));
        };
        let (present, rest) = input.split_first().ok_or(ShapeError::UnexpectedEnd)?;
        *input = rest;
        if *present != 0 {
            self.core.remove(start, rest)?;
            return walk.value(entry, input, level, self);
        }
        let name = <&[u8]>::decode(input).map_err(|_| ShapeError::Malformed)?;
        let name = core::str::from_utf8(name).map_err(|_| ShapeError::Malformed)?;
        let id = self
            .keys
            .iter()
            .find(|keys| keys.registry == registry)
            .and_then(|keys| keys.keys.iter().position(|key| body::same_key(key, name)))
            .and_then(|at| at.checked_add(1))
            .and_then(|at| i32::try_from(at).ok());
        let Some(id) = id else {
            return Err(self.core.fail(TranslateError::Malformed(Malformed::Stack)));
        };
        self.core.replace(start, input, &VarInt(id)).map(drop)
    }

    fn holder(
        &mut self,
        walk: WireCheck<'_>,
        root: NodeId,
        input: &mut &'a [u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        self.retarget_pending()?;
        let mut checked = *input;
        walk.value(root, &mut checked, level, &mut CheckOnly)?;
        match (self.hop, walk.node(root)) {
            (Hop::Down, Some(Shape::Stack)) => self.template_to_stack(input, level),
            (Hop::Down, Some(Shape::List { single, .. })) => {
                let count = holder_count(input)?;
                let stack = single.nested_level(count, level);
                (0..count).try_for_each(|_| self.template_to_stack(input, stack))
            }
            (Hop::Down, Some(Shape::Slots { .. })) => {
                let count = holder_count(input)?;
                let stack = level.saturating_add(2);
                for _ in 0..count {
                    let at = *input;
                    let (present, rest) = input.split_first().ok_or(ShapeError::UnexpectedEnd)?;
                    *input = rest;
                    if *present != 0 {
                        self.core.remove(at, rest)?;
                        self.template_to_stack(input, stack)?;
                    }
                }
                Ok(())
            }
            (Hop::Up, Some(Shape::WireStack(empty))) => {
                self.stack_to_template(input, level, *empty)
            }
            (Hop::Up, Some(Shape::List { item, single, .. })) => {
                let Some(Shape::WireStack(empty)) = walk.node(*item) else {
                    return Err(self.core.fail(TranslateError::Internal));
                };
                let empty = *empty;
                let count = holder_count(input)?;
                let stack = single.nested_level(count, level);
                (0..count).try_for_each(|_| self.stack_to_template(input, stack, empty))
            }
            _ => Err(self.core.fail(TranslateError::Internal)),
        }
    }

    fn template_to_stack(&mut self, input: &mut &'a [u8], level: u32) -> Result<(), ShapeError> {
        let start = *input;
        let mut peek = start;
        stack_var_int(&mut peek)?;
        let count_at = peek;
        let count = stack_var_int(&mut peek)?;
        if !(1..=MAX_COUNT).contains(&count) {
            return Err(self.core.fail(TranslateError::Unsupported));
        }
        let item = self.core.field(start, start)?;
        self.core.insert(&item, &VarInt(count))?;
        self.core.remove(count_at, peek)?;
        let keys = self.keys;
        self.core.nested(
            StackForm::Template,
            input,
            level,
            &mut |core, input, level| {
                SHAPES_775.patch(input, level, &mut Splice::new(Hop::Down, core, keys))
            },
        )
    }

    fn stack_to_template(
        &mut self,
        input: &mut &'a [u8],
        level: u32,
        empty: EmptyStack,
    ) -> Result<(), ShapeError> {
        let start = *input;
        let mut peek = start;
        let count = stack_var_int(&mut peek)?;
        if count == 0 && empty == EmptyStack::Allowed {
            *input = peek;
            return Ok(());
        }
        if !(1..=MAX_COUNT).contains(&count) {
            return Err(self.core.fail(TranslateError::Malformed(Malformed::Stack)));
        }
        if empty == EmptyStack::Allowed {
            let present = self.core.field(start, start)?;
            self.core.insert(&present, &PRESENT)?;
        }
        let count_end = peek;
        stack_var_int(&mut peek)?;
        let after_item = self.core.field(peek, peek)?;
        self.core.insert(&after_item, &VarInt(count))?;
        self.core.remove(start, count_end)?;
        let keys = self.keys;
        self.core
            .nested(StackForm::Stack, input, level, &mut |core, input, level| {
                SHAPES_774.patch(input, level, &mut Splice::new(Hop::Up, core, keys))
            })
    }

    fn predicate(&mut self, id: i32, token: Token<'a>) -> Result<i32, ShapeError> {
        let source = self.core.source();
        let from = source
            .len()
            .checked_sub(token.at.len())
            .and_then(|offset| offset.checked_sub(1))
            .and_then(|offset| source.get(offset..));
        let Some(from) = from else {
            return Err(self.core.fail(TranslateError::Internal));
        };
        let mut after = token.rest;
        mcrs_minecraft_nbt::split_wire(&mut after)
            .map_err(|_| self.core.fail(TranslateError::Malformed(Malformed::Stack)))?;
        self.core.remove(from, after)?;
        self.core.count(1);
        self.cuts = self.cuts.saturating_add(1);
        Ok(id)
    }
}

impl<'a> WireSink<'a> for Splice<'_, '_, 'a, '_, '_> {
    type Mark = Count<'a>;

    fn entry(
        &mut self,
        table: NameTable,
        id: i32,
        form: IdForm,
        token: Token<'a>,
    ) -> Result<i32, ShapeError> {
        let villager =
            u32::try_from(id).ok() == Some(newer::data_component_predicate_type::VILLAGER_VARIANT);
        if self.hop == Hop::Down && table == NameTable::DataComponentPredicateType && villager {
            return self.predicate(id, token);
        }
        self.core.entry(table, id, form, token)
    }

    fn component(&mut self, raw: i32, token: Token<'a>) -> Result<Patch, ShapeError> {
        let Ok(source) = u32::try_from(raw) else {
            return Ok(Patch::Keep(raw));
        };
        self.retarget_pending()?;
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
        let deferred = u16::try_from(source).ok().is_some_and(|id| {
            matches!(
                special(self.hop, ComponentType(id)),
                Some(Special::DamageTypes | Special::BlocksAttacks)
            )
        });
        if deferred {
            self.pending = Some(Pending {
                source,
                target,
                token,
            });
            return Ok(Patch::Keep(raw));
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
            Some(Special::Holder) => self.holder(walk, root, input, level),
            Some(Special::Reference(registry)) => {
                self.reference(walk, root, input, level, registry)
            }
            Some(Special::DamageTypes) => self.damage_types(walk, root, input, level),
            Some(Special::BlocksAttacks) => self.blocks_attacks(walk, root, input, level),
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
        self.retarget_pending()?;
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
                .text(token, |e, field| body::HOVERS.text(e, field)),
            Hop::Up => Ok(()),
        }
    }
}

fn slot_display(
    rules: &StackRules,
    stacks: &mut Stacks<'_>,
    e: &mut Editor<'_, '_>,
    depth: u32,
) -> Result<(), TranslateError> {
    let depth = depth
        .checked_sub(1)
        .ok_or(TranslateError::Budget(BudgetKind::Nesting))?;
    let mut peek = e.rest();
    let kind = VarInt::decode(&mut peek).map_err(|_| MALFORMED)?.0;
    if kind == WITH_ANY_POTION {
        let inner = VarInt::decode(&mut peek).map_err(|_| MALFORMED)?.0;
        if inner == ITEM || inner == ITEM_STACK {
            stacks.count(1);
            return potions(rules, stacks, e);
        }
    }
    let kind_field = e.read::<VarInt>()?;
    let written = match kind {
        EMPTY | ANY_FUEL => return Ok(()),
        WITH_ANY_POTION => {
            e.remove(&kind_field)?;
            stacks.count(1);
            return slot_display(rules, stacks, e, depth);
        }
        ONLY_WITH_COMPONENT => {
            e.remove(&kind_field)?;
            stacks.count(1);
            slot_display(rules, stacks, e, depth)?;
            let component = e.read::<VarInt>()?;
            return e.remove(&component);
        }
        DYED => {
            e.remove(&kind_field)?;
            stacks.count(1);
            let dye = e.span(|e| slot_display(rules, stacks, e, depth))?;
            e.remove(&dye)?;
            return slot_display(rules, stacks, e, depth);
        }
        ITEM => OLDER_ITEM,
        ITEM_STACK => OLDER_ITEM_STACK,
        TAG => OLDER_TAG,
        SMITHING_TRIM => OLDER_SMITHING_TRIM,
        WITH_REMAINDER => OLDER_WITH_REMAINDER,
        COMPOSITE => OLDER_COMPOSITE,
        _ => return Err(MALFORMED),
    };
    e.replace(&kind_field, &VarInt(written))?;
    match kind {
        ITEM => e.map_var_int(&stacks.remaps().item).map(drop),
        ITEM_STACK => (rules.template)(stacks, e),
        TAG => e.read::<&[u8]>().map(drop),
        SMITHING_TRIM => {
            slot_display(rules, stacks, e, depth)?;
            slot_display(rules, stacks, e, depth)?;
            e.trim_pattern_holder()
        }
        WITH_REMAINDER => {
            slot_display(rules, stacks, e, depth)?;
            slot_display(rules, stacks, e, depth)
        }
        _ => {
            let listed = e.read::<VarInt>()?.value().0;
            (0..listed).try_for_each(|_| slot_display(rules, stacks, e, depth))
        }
    }
}

fn potions(
    rules: &StackRules,
    stacks: &mut Stacks<'_>,
    e: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    let start = e.rest();
    let at = e.between(start, start)?;
    let display = e.span(|e| {
        e.read::<VarInt>()?;
        let inner = e.read::<VarInt>()?.value().0;
        let mut rest = e.rest();
        let item = VarInt::decode(&mut rest).map_err(|_| MALFORMED)?.0;
        if inner == ITEM {
            e.read::<VarInt>()?;
        } else {
            (rules.template)(stacks, e)?;
        }
        Ok(item)
    })?;
    let remaps = stacks.remaps();
    let item = u32::try_from(*display.value()).map_err(|_| MALFORMED)?;
    let item = remaps.item.wire(item)?;
    let potions = remaps
        .potion
        .to()
        .domain_len(remaps.potion.domain())
        .ok_or(TranslateError::Internal)?;
    let potions = i32::try_from(potions).map_err(|_| TranslateError::Internal)?;
    e.remove(&display)?;
    e.insert(&at, &(VarInt(OLDER_COMPOSITE), VarInt(potions)))?;
    let stack = [
        VarInt(OLDER_ITEM_STACK),
        ONE,
        VarInt(item),
        ONE,
        NONE,
        VarInt(i32::from(POTION_CONTENTS)),
    ];
    (0..potions).try_for_each(|potion| e.insert(&at, &(stack, PRESENT, VarInt(potion), ABSENT)))
}
