use crate::block_entity;
use crate::body;
use crate::data::DEFAULT_PATCHES;
use crate::data::REMOVED_DEFAULTS;
use alloc::vec::Vec;
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_shape::CheckOnly;
use mcrs_minecraft_item_shape::Cut;
use mcrs_minecraft_item_shape::Field;
use mcrs_minecraft_item_shape::IdForm;
use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_item_shape::NodeId;
use mcrs_minecraft_item_shape::Patch;
use mcrs_minecraft_item_shape::SHAPES_776;
use mcrs_minecraft_item_shape::SHAPES_777;
use mcrs_minecraft_item_shape::Shape;
use mcrs_minecraft_item_shape::ShapeError;
use mcrs_minecraft_item_shape::ShapeTable;
use mcrs_minecraft_item_shape::Tag;
use mcrs_minecraft_item_shape::Token;
use mcrs_minecraft_item_shape::WireCheck;
use mcrs_minecraft_item_shape::WireSink;
use mcrs_minecraft_item_stack_wire::scan_wire;
use mcrs_minecraft_nbt::MAX_DEPTH;
use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::RawBytes;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_translation_core::Editor;
use mcrs_minecraft_protocol_translation_core::MALFORMED;
use mcrs_minecraft_protocol_translation_core::Malformed;
use mcrs_minecraft_protocol_translation_core::Part;
use mcrs_minecraft_protocol_translation_core::Remaps;
use mcrs_minecraft_protocol_translation_core::TranslateError;
use mcrs_minecraft_protocol_translation_core::ids::v776::play_clientbound as target;
use mcrs_minecraft_protocol_translation_core::ids::v777::play_clientbound as source;
use mcrs_minecraft_protocol_translation_core::registry_ids::v776 as older;
use mcrs_minecraft_protocol_translation_core::registry_ids::v777 as newer;
use mcrs_minecraft_protocol_translation_core::{HopContext, Records, SessionState};
use mcrs_minecraft_protocol_translation_stack::AdvancementPosition;
use mcrs_minecraft_protocol_translation_stack::DefaultPatch;
use mcrs_minecraft_protocol_translation_stack::StackForm;
use mcrs_minecraft_protocol_translation_stack::StackRules;
use mcrs_minecraft_protocol_translation_stack::StackSplice;
use mcrs_minecraft_protocol_translation_stack::Stacks;
use mcrs_minecraft_protocol_translation_stack::TagForm;
use mcrs_minecraft_protocol_translation_stack::slot_display;
use mcrs_minecraft_protocol_translation_stack::splice_required;
use mcrs_minecraft_protocol_translation_stack::splice_stack;
use mcrs_minecraft_protocol_translation_stack::{ItemPacketIds, ItemPackets, item_packet};

pub(crate) const STACK_COMPONENTS_LEVEL: u32 = 2;
pub(crate) const POTION_COMPOUND_TAG: u8 = 10;
pub(crate) const NBT_END: u8 = 0;
pub(crate) const NBT_STRING: u8 = 8;
pub(crate) const NBT_LIST: u8 = 9;
pub(crate) const POTIONS: &[u8] = b"potions";
const EFFECTS: &[u8] = b"effects";
pub(crate) const MIN_USE_SECONDS: f32 = 0.05;
pub(crate) const DARKER_TRIM_ASSETS: [&str; 5] = ["iron", "netherite", "copper", "gold", "diamond"];

pub(crate) fn component_down(remaps: &Remaps, source: u32) -> Option<u32> {
    if source == u32::from(newer::data_component_type::ATTACK_ANIMATION) {
        Some(u32::from(older::data_component_type::SWING_ANIMATION))
    } else {
        remaps.data_component_type.get(source)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Hop {
    Down,
    Up,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Special {
    PotDecorations,
    Trim,
    TrimMaterial,
    Instrument,
    ConsumeEffects,
    MapDecorations,
    NbtData,
    Holder,
}

pub(crate) const HOLDERS: [u16; 5] = [
    newer::data_component_type::BUNDLE_CONTENTS,
    newer::data_component_type::CONTAINER,
    newer::data_component_type::CHARGED_PROJECTILES,
    newer::data_component_type::USE_REMAINDER,
    newer::data_component_type::SULFUR_CUBE_CONTENT,
];

pub(crate) fn special(hop: Hop, component: ComponentType) -> Option<Special> {
    let (pots, trim, material, instrument, nbt) = match hop {
        Hop::Down => (
            newer::data_component_type::POT_DECORATIONS,
            newer::data_component_type::TRIM,
            newer::data_component_type::PROVIDES_TRIM_MATERIAL,
            newer::data_component_type::INSTRUMENT,
            [
                newer::data_component_type::ENTITY_DATA,
                newer::data_component_type::BUCKET_ENTITY_DATA,
                newer::data_component_type::BLOCK_ENTITY_DATA,
            ],
        ),
        Hop::Up => (
            older::data_component_type::POT_DECORATIONS,
            older::data_component_type::TRIM,
            older::data_component_type::PROVIDES_TRIM_MATERIAL,
            older::data_component_type::INSTRUMENT,
            [
                older::data_component_type::ENTITY_DATA,
                older::data_component_type::BUCKET_ENTITY_DATA,
                older::data_component_type::BLOCK_ENTITY_DATA,
            ],
        ),
    };
    let id = component.0;
    if hop == Hop::Down && id == newer::data_component_type::MAP_DECORATIONS {
        Some(Special::MapDecorations)
    } else if hop == Hop::Down && HOLDERS.contains(&id) {
        Some(Special::Holder)
    } else if nbt.contains(&id) {
        Some(Special::NbtData)
    } else if id == pots {
        Some(Special::PotDecorations)
    } else if id == trim {
        Some(Special::Trim)
    } else if id == material {
        Some(Special::TrimMaterial)
    } else if id == instrument {
        Some(Special::Instrument)
    } else if id == older::data_component_type::CONSUMABLE
        || id == older::data_component_type::DEATH_PROTECTION
    {
        Some(Special::ConsumeEffects)
    } else {
        None
    }
}

pub(crate) fn effect_cases<'t>(walk: WireCheck<'t>, field: &Field) -> Option<&'t [NodeId]> {
    let Some(Shape::List { item, .. }) = walk.node(field.shape) else {
        return None;
    };
    match walk.node(*item) {
        Some(Shape::Choice {
            tag:
                Tag::Entry {
                    registry: NameTable::ConsumeEffectType,
                    ..
                },
            cases,
            ..
        }) => Some(cases),
        _ => None,
    }
}

pub(crate) fn is_teleport(fields: &[Field]) -> bool {
    fields.iter().any(|field| field.name == "diameter")
}

pub(crate) fn plain_side(mut side: &[u8]) -> Result<bool, TranslateError> {
    stack_var_int(&mut side)?;
    let count = stack_var_int(&mut side)?;
    let added = stack_var_int(&mut side)?;
    let removed = stack_var_int(&mut side)?;
    Ok(count == 1 && added == 0 && removed == 0)
}

pub(crate) struct PotionPredicate<'s> {
    pub(crate) potions: Option<(u8, &'s [u8])>,
    pub(crate) effects: bool,
}

pub(crate) fn potions(span: &[u8]) -> Result<PotionPredicate<'_>, ()> {
    let mut rest = match span.split_first() {
        Some((&POTION_COMPOUND_TAG, rest)) => rest,
        _ => return Err(()),
    };
    let mut predicate = PotionPredicate {
        potions: None,
        effects: false,
    };
    loop {
        let (&tag, tail) = rest.split_first().ok_or(())?;
        if tag == NBT_END {
            return Ok(predicate);
        }
        let (length, tail) = tail.split_first_chunk::<2>().ok_or(())?;
        let (name, tail) = tail
            .split_at_checked(usize::from(u16::from_be_bytes(*length)))
            .ok_or(())?;
        let mut after = tail;
        skip_payload(tag, &mut after, MAX_DEPTH)?;
        if name == POTIONS {
            if tag != NBT_STRING && tag != NBT_LIST {
                return Err(());
            }
            let used = tail.len().checked_sub(after.len()).ok_or(())?;
            predicate.potions = Some((tag, tail.get(..used).ok_or(())?));
        } else if name == EFFECTS {
            predicate.effects = true;
        }
        rest = after;
    }
}

fn skip_payload(tag: u8, input: &mut &[u8], depth: u32) -> Result<(), ()> {
    let fixed = |input: &mut &[u8], count: usize| {
        *input = input.get(count..).ok_or(())?;
        Ok(())
    };
    let int = |input: &mut &[u8]| {
        let (bytes, rest) = input.split_first_chunk::<4>().ok_or(())?;
        *input = rest;
        usize::try_from(i32::from_be_bytes(*bytes)).map_err(|_| ())
    };
    let short = |input: &mut &[u8]| {
        let (bytes, rest) = input.split_first_chunk::<2>().ok_or(())?;
        *input = rest;
        Ok(usize::from(u16::from_be_bytes(*bytes)))
    };
    match tag {
        1 => fixed(input, 1),
        2 => fixed(input, 2),
        3 | 5 => fixed(input, 4),
        4 | 6 => fixed(input, 8),
        7 => {
            let count = int(input)?;
            fixed(input, count)
        }
        NBT_STRING => {
            let count = short(input)?;
            fixed(input, count)
        }
        NBT_LIST => {
            let depth = depth.checked_sub(1).ok_or(())?;
            let (&element, rest) = input.split_first().ok_or(())?;
            *input = rest;
            for _ in 0..int(input)? {
                skip_payload(element, input, depth)?;
            }
            Ok(())
        }
        POTION_COMPOUND_TAG => {
            let depth = depth.checked_sub(1).ok_or(())?;
            loop {
                let (&entry, rest) = input.split_first().ok_or(())?;
                *input = rest;
                if entry == NBT_END {
                    return Ok(());
                }
                let name = short(input)?;
                fixed(input, name)?;
                skip_payload(entry, input, depth)?;
            }
        }
        11 => {
            let count = int(input)?;
            fixed(input, count.checked_mul(4).ok_or(())?)
        }
        12 => {
            let count = int(input)?;
            fixed(input, count.checked_mul(8).ok_or(())?)
        }
        _ => Err(()),
    }
}

pub(crate) fn stack_var_int(input: &mut &[u8]) -> Result<i32, TranslateError> {
    VarInt::decode(input)
        .map(|value| value.0)
        .map_err(|_| malformed())
}

pub(crate) const fn malformed() -> TranslateError {
    TranslateError::Malformed(Malformed::Stack)
}

const POT_SIDES: usize = 4;
const TRIM_PALETTE_PREFIX: &str = "minecraft:trim/";

pub(crate) static RULES_776: StackRules = StackRules {
    stack: down,
    template: template_down,
    required,
    slot_display,
    component: component_down,
    tags: TagForm::HolderSet,
    advancement: AdvancementPosition::AfterRequirements,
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
    let mut stacks = Stacks::new(&hop.down, &[], &mut session.counters.degraded);
    let (edits, scratch) = (&mut session.edits, &mut session.scratch);
    item_packet(&RULES_776, &mut stacks, edits, scratch, id, body, out)
}

pub(crate) fn down(
    stacks: &mut Stacks<'_>,
    editor: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    let mut probe = editor.rest();
    scan_wire(&SHAPES_777, &mut probe, &mut |_, _| {}, &mut |_| {})
        .map_err(TranslateError::from)?;
    walk(Hop::Down, StackForm::Stack, stacks, editor)
}

pub(crate) fn template_down(
    stacks: &mut Stacks<'_>,
    editor: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    walk(Hop::Down, StackForm::Template, stacks, editor)
}

pub(crate) fn up(
    stacks: &mut Stacks<'_>,
    editor: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    let stack = editor.span(|editor| walk(Hop::Up, StackForm::Stack, stacks, editor))?;
    editor.check(&stack, whole_stack)
}

fn required(
    stacks: &mut Stacks<'_>,
    editor: &mut Editor<'_, '_>,
    scratch: &mut Vec<u8>,
) -> Result<(), TranslateError> {
    splice_required(
        stacks,
        &DEFAULT_PATCHES,
        &SHAPES_777,
        editor,
        scratch,
        |core, input| {
            SHAPES_777.patch(
                input,
                STACK_COMPONENTS_LEVEL,
                &mut Splice::new(Hop::Down, core),
            )
        },
    )
}

fn walk(
    hop: Hop,
    form: StackForm,
    stacks: &mut Stacks<'_>,
    editor: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    let table: &'static [DefaultPatch] = match hop {
        Hop::Down => &DEFAULT_PATCHES,
        Hop::Up => &[],
    };
    let mut rest = editor.rest();
    let mut core = StackSplice::new(stacks, table, editor, rest);
    splice_stack(&mut core, form, &mut rest, |core, input| {
        shapes(hop).patch(input, STACK_COMPONENTS_LEVEL, &mut Splice::new(hop, core))
    })?;
    editor.read_to(rest).map(drop)
}

fn whole_stack(bytes: &[u8]) -> Result<(), TranslateError> {
    let mut rest = bytes;
    scan_wire(&SHAPES_777, &mut rest, &mut |_, _| {}, &mut |_| {}).map_err(TranslateError::from)?;
    if rest.is_empty() {
        Ok(())
    } else {
        Err(malformed())
    }
}

const fn shapes(hop: Hop) -> &'static ShapeTable<'static> {
    match hop {
        Hop::Down => &SHAPES_777,
        Hop::Up => &SHAPES_776,
    }
}

struct Splice<'s, 'c, 'a, 'e> {
    core: &'s mut StackSplice<'c, 'a, 'e>,
    hop: Hop,
    cut_predicates: u32,
}

impl<'s, 'c, 'a, 'e> Splice<'s, 'c, 'a, 'e> {
    fn new(hop: Hop, core: &'s mut StackSplice<'c, 'a, 'e>) -> Self {
        Self {
            core,
            hop,
            cut_predicates: 0,
        }
    }

    fn insert_text(&mut self, after: &Part<'a, ()>, parts: &[&str]) -> Result<(), ShapeError> {
        let length = parts.iter().map(|part| part.len()).sum::<usize>();
        let length = u32::try_from(length).map_err(|_| self.core.fail(TranslateError::Internal))?;
        let length = self.core.var_int(length)?;
        self.core.insert(after, &length)?;
        for part in parts {
            self.core.insert(after, &RawBytes(part.as_bytes()))?;
        }
        Ok(())
    }

    fn read_text(&mut self, input: &mut &'a [u8]) -> Result<&'a str, ShapeError> {
        let length = VarInt::decode(input)
            .map_err(|_| self.core.fail(MALFORMED))?
            .0;
        let length = usize::try_from(length).map_err(|_| self.core.fail(malformed()))?;
        let (text, rest) = input
            .split_at_checked(length)
            .ok_or_else(|| self.core.fail(malformed()))?;
        *input = rest;
        core::str::from_utf8(text).map_err(|_| self.core.fail(malformed()))
    }

    fn read_count(&mut self, input: &mut &'a [u8]) -> Result<u32, ShapeError> {
        let count = VarInt::decode(input)
            .map_err(|_| self.core.fail(MALFORMED))?
            .0;
        u32::try_from(count).map_err(|_| self.core.fail(malformed()))
    }

    fn pots(
        &mut self,
        walk: WireCheck<'_>,
        root: NodeId,
        input: &mut &'a [u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        let Some(Shape::Record { fields, .. }) = walk.node(root) else {
            return Err(self.core.fail(TranslateError::Internal));
        };
        let start = *input;
        let at = self.core.field(start, start)?;
        let sides =
            u32::try_from(fields.len()).map_err(|_| self.core.fail(TranslateError::Internal))?;
        let sides = self.core.var_int(sides)?;
        self.core.insert(&at, &sides)?;
        let inner = level.saturating_add(1);
        for field in *fields {
            let Some(Shape::Optional(stack)) = walk.node(field.shape) else {
                return Err(self.core.fail(TranslateError::Internal));
            };
            let (present, rest) = input.split_first().ok_or(ShapeError::UnexpectedEnd)?;
            *input = rest;
            if *present == 0 {
                let brick = self.core.var_int(older::item::BRICK)?;
                self.core.insert(&at, &brick)?;
                continue;
            }
            let mut peek = *input;
            let item = VarInt::decode(&mut peek)
                .map_err(|_| self.core.fail(MALFORMED))?
                .0;
            let remap = self.core.remaps().item;
            let target = u32::try_from(item)
                .map_err(|_| self.core.fail(malformed()))
                .and_then(|item| remap.map(item).map_err(|error| self.core.fail(error)))?;
            let target = self.core.var_int(target)?;
            self.core.insert(&at, &target)?;
            if !plain_side(input).map_err(|error| self.core.fail(error))? {
                self.core.count(1);
            }
            walk.value(*stack, input, inner, &mut CheckOnly)?;
        }
        self.core.remove(start, input)
    }

    fn pots_up(&mut self, input: &mut &'a [u8]) -> Result<(), ShapeError> {
        let start = *input;
        let at = self.core.field(start, start)?;
        let listed = usize::try_from(self.read_count(input)?)
            .map_err(|_| self.core.fail(TranslateError::Internal))?;
        if listed > POT_SIDES {
            return Err(self.core.fail(malformed()));
        }
        let items = self.core.remaps().item;
        for side in 0..POT_SIDES {
            let id = if side < listed {
                self.read_count(input)?
            } else {
                older::item::BRICK
            };
            let target = items.map(id).map_err(|error| self.core.fail(error))?;
            let target = self.core.var_int(target)?;
            self.core
                .insert(&at, &(1u8, target, VarInt(1), (VarInt(0), VarInt(0))))?;
        }
        self.core.remove(start, input)
    }

    fn trim(
        &mut self,
        walk: WireCheck<'_>,
        root: NodeId,
        input: &mut &'a [u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        let Some(Shape::Record { fields, .. }) = walk.node(root) else {
            return Err(self.core.fail(TranslateError::Internal));
        };
        let Some((material, rest)) = fields.split_first() else {
            return Err(self.core.fail(TranslateError::Internal));
        };
        let at = *input;
        let mut peek = *input;
        if self.read_count(&mut peek)? != 0 {
            walk.fields(core::slice::from_ref(material), input, level, self)?;
        } else {
            *input = peek;
            self.direct_material(walk, material.shape, at, input, level)?;
        }
        walk.fields(rest, input, level, self)
    }

    fn provided_material(
        &mut self,
        walk: WireCheck<'_>,
        root: NodeId,
        input: &mut &'a [u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        let at = *input;
        let mut peek = *input;
        if self.read_count(&mut peek)? != 0 {
            return walk.value(root, input, level, self);
        }
        *input = peek;
        self.direct_material(walk, root, at, input, level)
    }

    fn direct_material(
        &mut self,
        walk: WireCheck<'_>,
        shape: NodeId,
        at: &'a [u8],
        input: &mut &'a [u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        let Some(Shape::EntryOrInline {
            inline: Some(inline),
            ..
        }) = walk.node(shape)
        else {
            return Err(self.core.fail(TranslateError::Internal));
        };
        let Some(Shape::Record { fields, .. }) = walk.node(*inline) else {
            return Err(self.core.fail(TranslateError::Internal));
        };
        let Some(description) = fields.last() else {
            return Err(self.core.fail(TranslateError::Internal));
        };
        self.trim_material(at, input)?;
        walk.fields(core::slice::from_ref(description), input, level, self)
    }

    fn trim_material(&mut self, at: &'a [u8], input: &mut &'a [u8]) -> Result<(), ShapeError> {
        if self.hop == Hop::Up {
            return self.trim_material_up(at, input);
        }
        let palette = self.read_text(input)?;
        let path = palette.split_once(':').map_or(palette, |(_, path)| path);
        let asset = path.rsplit_once('/').map_or(path, |(_, name)| name);
        let material = self.core.replace(at, input, &VarInt(0))?;
        self.insert_text(&material, &[asset])?;
        if DARKER_TRIM_ASSETS.contains(&asset) {
            self.core.insert(&material, &VarInt(1))?;
            self.insert_text(&material, &["minecraft:", asset])?;
            self.insert_text(&material, &[asset, "_darker"])
        } else {
            self.core.insert(&material, &VarInt(0))
        }
    }

    fn trim_material_up(&mut self, at: &'a [u8], input: &mut &'a [u8]) -> Result<(), ShapeError> {
        let asset = self.read_text(input)?;
        for _ in 0..self.read_count(input)? {
            self.read_text(input)?;
            self.read_text(input)?;
        }
        let length = TRIM_PALETTE_PREFIX.len().saturating_add(asset.len());
        let length = u32::try_from(length).map_err(|_| self.core.fail(TranslateError::Internal))?;
        let length = self.core.var_int(length)?;
        let palette = (
            VarInt(0),
            length,
            RawBytes(TRIM_PALETTE_PREFIX.as_bytes()),
            RawBytes(asset.as_bytes()),
        );
        self.core.replace(at, input, &palette).map(drop)
    }

    fn instrument(
        &mut self,
        walk: WireCheck<'_>,
        root: NodeId,
        input: &mut &'a [u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        let Some(Shape::EntryOrInline {
            inline: Some(inline),
            ..
        }) = walk.node(root)
        else {
            return Err(self.core.fail(TranslateError::Internal));
        };
        let Some(Shape::Record { fields, .. }) = walk.node(*inline) else {
            return Err(self.core.fail(TranslateError::Internal));
        };
        let mut peek = *input;
        if self.read_count(&mut peek)? != 0 {
            return walk.value(root, input, level, self);
        }
        *input = peek;
        match (self.hop, fields) {
            (Hop::Down, [sound, _, range, damage, description]) => {
                walk.fields(core::slice::from_ref(sound), input, level, self)?;
                self.floor_use_duration(input)?;
                walk.fields(core::slice::from_ref(range), input, level, self)?;
                let at = *input;
                walk.fields(core::slice::from_ref(damage), input, level, &mut CheckOnly)?;
                let mut removed = at;
                if VarInt::decode(&mut removed)
                    .map_err(|_| self.core.fail(MALFORMED))?
                    .0
                    != 0
                {
                    self.core.count(1);
                }
                self.core.remove(at, input)?;
                walk.fields(core::slice::from_ref(description), input, level, self)
            }
            (Hop::Up, [sound, duration, range, description]) => {
                walk.fields(&[*sound, *duration, *range], input, level, self)?;
                let at = self.core.field(input, input)?;
                self.core.insert(&at, &0u8)?;
                walk.fields(core::slice::from_ref(description), input, level, self)
            }
            _ => Err(self.core.fail(TranslateError::Internal)),
        }
    }

    fn consume_effects(
        &mut self,
        walk: WireCheck<'_>,
        root: NodeId,
        input: &mut &'a [u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        let Some(Shape::Record { fields, .. }) = walk.node(root) else {
            return Err(self.core.fail(TranslateError::Internal));
        };
        for field in *fields {
            match effect_cases(walk, field) {
                Some(cases) => self.effect_list(walk, cases, input, level)?,
                None => walk.fields(core::slice::from_ref(field), input, level, self)?,
            }
        }
        Ok(())
    }

    fn effect_list(
        &mut self,
        walk: WireCheck<'_>,
        cases: &[NodeId],
        input: &mut &'a [u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        let inner = level.saturating_add(1);
        for _ in 0..self.read_count(input)? {
            let kind = usize::try_from(self.read_count(input)?)
                .map_err(|_| self.core.fail(TranslateError::Internal))?;
            let case = cases.get(kind).ok_or_else(|| self.core.fail(malformed()))?;
            match walk.node(*case) {
                Some(Shape::Record { fields, .. }) if is_teleport(fields) => {
                    self.teleport(walk, fields, input, inner)?;
                }
                _ => walk.value(*case, input, inner, self)?,
            }
        }
        Ok(())
    }

    fn teleport(
        &mut self,
        walk: WireCheck<'_>,
        fields: &[Field],
        input: &mut &'a [u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        if self.hop == Hop::Up {
            let at = *input;
            walk.fields(fields, input, level, &mut CheckOnly)?;
            let teleport = self.core.field(at, input)?;
            return self
                .core
                .replace(at, input, &(RawBytes(teleport.bytes()), 1u8))
                .map(drop);
        }
        let Some((diameter, particles)) = fields.split_first() else {
            return Err(self.core.fail(TranslateError::Internal));
        };
        walk.fields(core::slice::from_ref(diameter), input, level, self)?;
        let at = *input;
        walk.fields(particles, input, level, &mut CheckOnly)?;
        if at.first() == Some(&0) {
            self.core.count(1);
        }
        self.core.remove(at, input)
    }

    fn potion_predicate(&mut self, id: i32, token: Token<'a>) -> Result<i32, ShapeError> {
        let mut after = token.rest;
        let span =
            mcrs_minecraft_nbt::split_wire(&mut after).map_err(|_| self.core.fail(malformed()))?;
        if self.hop == Hop::Up {
            let (tag, payload) = match span.split_first() {
                Some((&tag, payload)) if tag == NBT_STRING || tag == NBT_LIST => (tag, payload),
                _ => return Err(self.core.fail(malformed())),
            };
            let name = u16::try_from(POTIONS.len())
                .map_err(|_| self.core.fail(TranslateError::Internal))?;
            let compound = (
                (POTION_COMPOUND_TAG, tag, name),
                RawBytes(POTIONS),
                RawBytes(payload),
                NBT_END,
            );
            self.core.replace(token.rest, after, &compound)?;
            return Ok(id);
        }
        match potions(span) {
            Err(()) => return Err(self.core.fail(malformed())),
            Ok(PotionPredicate {
                potions: Some((tag, payload)),
                effects,
            }) => {
                let predicate = self.core.replace(token.rest, after, &tag)?;
                self.core.insert(&predicate, &RawBytes(payload))?;
                if effects {
                    self.core.count(1);
                }
            }
            Ok(PotionPredicate { potions: None, .. }) => {
                let source = self.core.source();
                let from = source
                    .len()
                    .checked_sub(token.at.len())
                    .and_then(|offset| offset.checked_sub(1))
                    .and_then(|offset| source.get(offset..));
                let Some(from) = from else {
                    return Err(self.core.fail(TranslateError::Internal));
                };
                self.core.remove(from, after)?;
                self.core.count(1);
                self.cut_predicates = self.cut_predicates.saturating_add(1);
            }
        }
        Ok(id)
    }

    fn floor_use_duration(&mut self, input: &mut &'a [u8]) -> Result<(), ShapeError> {
        let at = *input;
        let (bytes, rest) = input
            .split_first_chunk::<4>()
            .ok_or(ShapeError::UnexpectedEnd)?;
        *input = rest;
        if f32::from_be_bytes(*bytes) == 0.0 {
            self.core
                .replace(at, input, &RawBytes(&MIN_USE_SECONDS.to_be_bytes()))?;
            self.core.count(1);
        }
        Ok(())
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
        let potions = match self.hop {
            Hop::Down => newer::data_component_predicate_type::POTION_CONTENTS,
            Hop::Up => older::data_component_predicate_type::POTION_CONTENTS,
        };
        if table == NameTable::DataComponentPredicateType && u32::try_from(id).ok() == Some(potions)
        {
            return self.potion_predicate(id, token);
        }
        self.core.entry(table, id, form, token)
    }

    fn component(&mut self, raw: i32, token: Token<'a>) -> Result<Patch, ShapeError> {
        let Ok(source) = u32::try_from(raw) else {
            return Ok(Patch::Keep(raw));
        };
        let mapped = match self.hop {
            Hop::Down => component_down(self.core.remaps(), source),
            Hop::Up => (source == u32::from(older::data_component_type::SWING_ANIMATION))
                .then_some(u32::from(newer::data_component_type::ATTACK_ANIMATION))
                .or_else(|| self.core.remaps().data_component_type.get(source)),
        };
        let Some(target) = mapped else {
            let removable =
                self.hop == Hop::Down || source == u32::from(older::data_component_type::MAP_COLOR);
            return if removable {
                Ok(Patch::Drop(raw))
            } else {
                Err(self.core.fail(TranslateError::MissingMapping {
                    domain: self.core.remaps().data_component_type.domain(),
                    id: source,
                }))
            };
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
        let hop = self.hop;
        match (special(hop, component), hop) {
            (Some(Special::PotDecorations), Hop::Down) => self.pots(walk, root, input, level),
            (Some(Special::PotDecorations), Hop::Up) => self.pots_up(input),
            (Some(Special::Trim), _) => self.trim(walk, root, input, level),
            (Some(Special::TrimMaterial), _) => self.provided_material(walk, root, input, level),
            (Some(Special::Instrument), _) => self.instrument(walk, root, input, level),
            (Some(Special::ConsumeEffects), _) => self.consume_effects(walk, root, input, level),
            (Some(Special::MapDecorations), _) => {
                self.core
                    .rewrite_nbt(walk, root, input, level, body::map_decorations)
            }
            (Some(Special::NbtData), Hop::Up) => {
                self.core
                    .rewrite_nbt(walk, root, input, level, block_entity::up)
            }
            (Some(Special::NbtData), Hop::Down) => {
                let mut dropped = 0;
                self.core
                    .rewrite_nbt(walk, root, input, level, |compound| {
                        dropped = block_entity::down(compound);
                    })?;
                self.core.count(dropped);
                Ok(())
            }
            (Some(Special::Holder), _) => {
                self.core
                    .holder(walk, root, input, level, |core, input, level| {
                        shapes(hop).patch(input, level, &mut Splice::new(hop, core))
                    })
            }
            (None, _) => walk.value(root, input, level, self),
        }
    }

    fn hold(&mut self, count: Token<'a>) -> Result<Part<'a, ()>, ShapeError> {
        self.core.hold(count)
    }

    fn recount(&mut self, mark: Part<'a, ()>, count: u32) -> Result<(), ShapeError> {
        let cut = core::mem::take(&mut self.cut_predicates);
        let count = count
            .checked_sub(cut)
            .ok_or_else(|| self.core.fail(TranslateError::Internal))?;
        self.core.recount(mark, count)
    }

    fn cut(&mut self, from: &'a [u8], to: &'a [u8], kind: Cut) -> Result<(), ShapeError> {
        let counted = match (kind, self.hop) {
            (Cut::Removal(ComponentType(component)), Hop::Down) => {
                self.core.has_default(&REMOVED_DEFAULTS, component)
            }
            _ => true,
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
