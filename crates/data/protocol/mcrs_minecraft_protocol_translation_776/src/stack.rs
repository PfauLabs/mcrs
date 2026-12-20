use crate::block_entity;
use crate::body;
use crate::data::DEFAULT_PATCHES;
use crate::data::REMOVED_DEFAULTS;
use crate::data::registry_ids::v776 as older;
use crate::data::registry_ids::v777 as newer;
use crate::default_patch::DefaultPatch;
use crate::default_patch::Defaults;
use crate::default_patch::RemovedDefault;
use alloc::vec::Vec;
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_shape::CheckOnly;
use mcrs_minecraft_item_shape::Cut;
use mcrs_minecraft_item_shape::Field;
use mcrs_minecraft_item_shape::IdForm;
use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_item_shape::NodeId;
use mcrs_minecraft_item_shape::Patch;
use mcrs_minecraft_item_shape::PatchEntry;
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
use mcrs_minecraft_nbt::split_wire_below;
use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::Encode;
use mcrs_minecraft_protocol::RawBytes;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol::nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_protocol::nbt::nbt_tag::NbtTag;
use mcrs_minecraft_protocol::nbt::without_nbt_budget;
use mcrs_minecraft_protocol_translation_core::BudgetKind;
use mcrs_minecraft_protocol_translation_core::Editor;
use mcrs_minecraft_protocol_translation_core::HolderId;
use mcrs_minecraft_protocol_translation_core::MALFORMED;
use mcrs_minecraft_protocol_translation_core::Malformed;
use mcrs_minecraft_protocol_translation_core::Part;
use mcrs_minecraft_protocol_translation_core::Remaps;
use mcrs_minecraft_protocol_translation_core::TranslateError;
use mcrs_minecraft_protocol_translation_core::entry;
use mcrs_minecraft_protocol_translation_rules::Hovers;
use mcrs_minecraft_recipe_key::slot_display_keys::SlotDisplayType;

pub(crate) const STACK_COMPONENTS_LEVEL: u32 = 2;
pub(crate) const POTION_COMPOUND_TAG: u8 = 10;
pub(crate) const NBT_END: u8 = 0;
pub(crate) const NBT_COMPOUND: u8 = 10;
pub(crate) const NBT_STRING: u8 = 8;
pub(crate) const NBT_LIST: u8 = 9;
pub(crate) const POTIONS: &[u8] = b"potions";
const EFFECTS: &[u8] = b"effects";
pub(crate) const MIN_USE_SECONDS: f32 = 0.05;
pub(crate) const DARKER_TRIM_ASSETS: [&str; 5] = ["iron", "netherite", "copper", "gold", "diamond"];

pub struct Stacks<'s> {
    pub(crate) remaps: &'s Remaps,
    pub(crate) holders: &'s [HolderId],
    pub(crate) counter: &'s mut u64,
}

impl<'s> Stacks<'s> {
    #[must_use]
    pub fn new(remaps: &'s Remaps, holders: &'s [HolderId], counter: &'s mut u64) -> Self {
        Self {
            remaps,
            holders,
            counter,
        }
    }

    #[must_use]
    pub fn remaps(&self) -> &'s Remaps {
        self.remaps
    }

    #[must_use]
    pub fn holders(&self) -> &'s [HolderId] {
        self.holders
    }

    pub fn count(&mut self, count: u64) {
        *self.counter = self.counter.saturating_add(count);
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum TagForm {
    Name,
    HolderSet,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum AdvancementPosition {
    InDisplay,
    AfterRequirements,
}

pub type StackWalk = fn(&mut Stacks<'_>, &mut Editor<'_, '_>) -> Result<(), TranslateError>;

pub type RequiredWalk =
    fn(&mut Stacks<'_>, &mut Editor<'_, '_>, &mut Vec<u8>) -> Result<(), TranslateError>;

pub type SlotDisplayWalk =
    fn(&StackRules, &mut Stacks<'_>, &mut Editor<'_, '_>, u32) -> Result<(), TranslateError>;

pub struct StackRules {
    pub stack: StackWalk,
    pub template: StackWalk,
    pub required: RequiredWalk,
    pub slot_display: SlotDisplayWalk,
    pub component: fn(&Remaps, u32) -> Option<u32>,
    pub tags: TagForm,
    pub advancement: AdvancementPosition,
    pub hovers: &'static Hovers,
}

pub(crate) fn component_down(remaps: &Remaps, source: u32) -> Option<u32> {
    if source == u32::from(newer::data_component_type::ATTACK_ANIMATION) {
        Some(u32::from(older::data_component_type::SWING_ANIMATION))
    } else {
        remaps.data_component_type.get(source)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum StackForm {
    Stack,
    Template,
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

pub(crate) fn holder_count(input: &mut &[u8]) -> Result<u32, ShapeError> {
    let count = VarInt::decode(input).map_err(|_| ShapeError::Malformed)?;
    u32::try_from(count.0).map_err(|_| ShapeError::Malformed)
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

pub static RULES_776: StackRules = StackRules {
    stack: down,
    template: template_down,
    required,
    slot_display,
    component: component_down,
    tags: TagForm::HolderSet,
    advancement: AdvancementPosition::AfterRequirements,
    hovers: &body::HOVERS,
};

pub fn down(stacks: &mut Stacks<'_>, editor: &mut Editor<'_, '_>) -> Result<(), TranslateError> {
    let mut probe = editor.rest();
    scan_wire(&SHAPES_777, &mut probe, &mut |_, _| {}, &mut |_| {})
        .map_err(TranslateError::from)?;
    walk(Hop::Down, StackForm::Stack, stacks, editor)
}

pub fn template_down(
    stacks: &mut Stacks<'_>,
    editor: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    walk(Hop::Down, StackForm::Template, stacks, editor)
}

pub fn up(stacks: &mut Stacks<'_>, editor: &mut Editor<'_, '_>) -> Result<(), TranslateError> {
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

pub fn splice_required(
    stacks: &mut Stacks<'_>,
    table: &'static [DefaultPatch],
    shapes: &ShapeTable<'_>,
    editor: &mut Editor<'_, '_>,
    scratch: &mut Vec<u8>,
    patch: impl for<'c, 'a, 'e> FnOnce(
        &mut StackSplice<'c, 'a, 'e>,
        &mut &'a [u8],
    ) -> Result<(), ShapeError>,
) -> Result<(), TranslateError> {
    let listed = editor.span(|e| {
        let listed = stack_part(e)?.value().0;
        for _ in 0..u32::try_from(listed).map_err(|_| malformed())? {
            let raw = stack_part(e)?.value().0;
            let component = u16::try_from(raw)
                .map(ComponentType)
                .map_err(|_| malformed())?;
            let mut rest = e.rest();
            shapes
                .check(
                    component,
                    &mut rest,
                    STACK_COMPONENTS_LEVEL.saturating_add(1),
                )
                .map_err(TranslateError::from)?;
            e.read_to(rest)?;
        }
        Ok(())
    })?;
    let mut entries = listed.bytes();
    let count = VarInt::decode(&mut entries).map_err(|_| TranslateError::Internal)?;
    scratch.clear();
    count
        .encode(&mut *scratch)
        .map_err(|_| TranslateError::Internal)?;
    let prefix = scratch.len();
    scratch.push(0);
    scratch.extend_from_slice(entries);
    let input = scratch.as_slice();
    editor.replace_source(&listed, input, |source| {
        let mut rest = input;
        let mut core = StackSplice::new(stacks, table, source, input);
        let walked = patch(&mut core, &mut rest);
        core.finish(walked, rest)?;
        let marker = input
            .get(prefix..)
            .zip(input.get(prefix.saturating_add(1)..))
            .ok_or(TranslateError::Internal)?;
        let marker = source.between(marker.0, marker.1)?;
        source.remove(&marker)
    })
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

fn stack_part<'a>(e: &mut Editor<'a, '_>) -> Result<Part<'a, VarInt>, TranslateError> {
    e.read::<VarInt>().map_err(|_| malformed())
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

pub fn splice_stack<'c, 'a, 'e>(
    splice: &mut StackSplice<'c, 'a, 'e>,
    form: StackForm,
    input: &mut &'a [u8],
    patch: impl FnOnce(&mut StackSplice<'c, 'a, 'e>, &mut &'a [u8]) -> Result<(), ShapeError>,
) -> Result<(), TranslateError> {
    let count = match form {
        StackForm::Stack => stack_var_int(input)?,
        StackForm::Template => 1,
    };
    let mut walked = Ok(());
    if count > 0 {
        let at = *input;
        let item = stack_var_int(input)?;
        walked = splice
            .entry(
                NameTable::Item,
                item,
                IdForm::Plain,
                Token { at, rest: input },
            )
            .map(|_| splice.set_item(item))
            .and_then(|()| match form {
                StackForm::Stack => Ok(()),
                StackForm::Template => stack_var_int(input)
                    .map(drop)
                    .map_err(|_| ShapeError::Malformed),
            })
            .and_then(|()| patch(splice, input));
    }
    splice.finish(walked, input)
}

pub struct StackSplice<'c, 'a, 'e> {
    editor: &'c mut Editor<'a, 'e>,
    remaps: &'c Remaps,
    holders: &'c [HolderId],
    counter: &'c mut u64,
    table: &'static [DefaultPatch],
    source: &'a [u8],
    item: Option<u32>,
    defaults: Defaults<Part<'a, ()>>,
    removal: Option<&'a [u8]>,
}

impl<'c, 'a, 'e> StackSplice<'c, 'a, 'e> {
    #[must_use]
    pub fn new(
        stacks: &'c mut Stacks<'_>,
        table: &'static [DefaultPatch],
        editor: &'c mut Editor<'a, 'e>,
        source: &'a [u8],
    ) -> Self {
        Self {
            editor,
            remaps: stacks.remaps,
            holders: stacks.holders,
            counter: &mut *stacks.counter,
            table,
            source,
            item: None,
            defaults: Defaults::default(),
            removal: None,
        }
    }

    #[must_use]
    pub fn remaps(&self) -> &'c Remaps {
        self.remaps
    }

    pub fn count(&mut self, count: u64) {
        *self.counter = self.counter.saturating_add(count);
    }

    #[must_use]
    pub fn has_default(&self, table: &[RemovedDefault], component: u16) -> bool {
        self.item
            .is_some_and(|item| RemovedDefault::has(table, component, item))
    }

    pub fn fail(&mut self, error: TranslateError) -> ShapeError {
        self.editor.stash(error)
    }

    pub fn field(&mut self, at: &'a [u8], rest: &'a [u8]) -> Result<Part<'a, ()>, ShapeError> {
        self.editor
            .between(at, rest)
            .map_err(|error| self.fail(error))
    }

    pub fn replace(
        &mut self,
        at: &'a [u8],
        rest: &'a [u8],
        value: &impl Encode,
    ) -> Result<Part<'a, ()>, ShapeError> {
        let field = self.field(at, rest)?;
        let replaced = self.editor.replace(&field, value);
        replaced.map_err(|error| self.fail(error))?;
        Ok(field)
    }

    pub fn remove(&mut self, at: &'a [u8], rest: &'a [u8]) -> Result<(), ShapeError> {
        let field = self.field(at, rest)?;
        let removed = self.editor.remove(&field);
        removed.map_err(|error| self.fail(error))
    }

    pub fn remove_entry(&mut self, at: &'a [u8], rest: &'a [u8]) -> Result<(), ShapeError> {
        let entry = self.field(at, rest)?;
        let field = match self.editor.collapse(&entry) {
            Ok(collapsed) => collapsed.field(),
            Err(error) => return Err(self.fail(error)),
        };
        let removed = self.editor.remove(&field);
        removed.map_err(|error| self.fail(error))
    }

    pub fn insert(&mut self, after: &Part<'a, ()>, value: &impl Encode) -> Result<(), ShapeError> {
        let inserted = self.editor.insert(after, value);
        inserted.map_err(|error| self.fail(error))
    }

    fn var_int(&mut self, value: u32) -> Result<VarInt, ShapeError> {
        i32::try_from(value)
            .map(VarInt)
            .map_err(|_| self.fail(TranslateError::Internal))
    }

    pub fn entry(
        &mut self,
        table: NameTable,
        id: i32,
        form: IdForm,
        token: Token<'a>,
    ) -> Result<i32, ShapeError> {
        entry(self.editor, self.remaps, table, id, form, token)
    }

    pub fn mention(&mut self, component: u32) {
        self.defaults.mention(component);
    }

    pub fn retarget(
        &mut self,
        source: u32,
        target: u32,
        token: Token<'a>,
    ) -> Result<(), ShapeError> {
        if target != source {
            let target = self.var_int(target)?;
            self.replace(token.at, token.rest, &target)?;
        }
        Ok(())
    }

    pub fn hold(&mut self, count: Token<'a>) -> Result<Part<'a, ()>, ShapeError> {
        let field = self.field(count.at, count.rest)?;
        self.defaults.hold(field);
        Ok(field)
    }

    pub fn recount(&mut self, mark: Part<'a, ()>, count: u32) -> Result<(), ShapeError> {
        if self.defaults.recount(mark, count) {
            return Ok(());
        }
        self.editor
            .recount(&mark, count)
            .map_err(|error| self.fail(error))
    }

    pub fn rewrite_nbt(
        &mut self,
        walk: WireCheck<'_>,
        root: NodeId,
        input: &mut &'a [u8],
        level: u32,
        rewrite: impl FnOnce(&mut NbtCompound),
    ) -> Result<(), ShapeError> {
        if let Some(Shape::TypedNbt(table)) = walk.node(root) {
            let at = *input;
            let id = VarInt::decode(input).map_err(|_| self.fail(MALFORMED))?.0;
            self.entry(*table, id, IdForm::Plain, Token { at, rest: input })?;
        }
        let at = *input;
        let span =
            split_wire_below(input, level.saturating_sub(1)).map_err(|_| self.fail(malformed()))?;
        if span.first() != Some(&NBT_COMPOUND) {
            return Ok(());
        }
        let mut compound = without_nbt_budget(|| NbtCompound::decode(&mut &*span))
            .map_err(|_| self.fail(malformed()))?;
        rewrite(&mut compound);
        self.replace(at, input, &compound).map(drop)
    }

    pub fn saved_tag(&mut self, nbt: Token<'a>) -> Result<NbtTag, ShapeError> {
        let span = nbt
            .at
            .len()
            .checked_sub(nbt.rest.len())
            .and_then(|len| nbt.at.get(..len))
            .ok_or_else(|| self.fail(TranslateError::Internal))?;
        without_nbt_budget(|| NbtTag::decode(&mut &*span)).map_err(|_| self.fail(malformed()))
    }

    pub fn remove_later(&mut self, start: &'a [u8]) -> Result<(), ShapeError> {
        if self.removal.replace(start).is_some() {
            return Err(self.fail(TranslateError::Internal));
        }
        Ok(())
    }

    pub fn walked(&mut self, entry: PatchEntry<'a>) -> Result<Patch, ShapeError> {
        let component = i32::from(entry.component.0);
        let inside = self.removal.is_some_and(|start| {
            entry.id.rest.len() >= start.len() && start.len() > entry.end.len()
        });
        if !inside {
            return Ok(Patch::Keep(component));
        }
        self.removal = None;
        self.remove_entry(entry.id.at, entry.end)?;
        self.count(1);
        Ok(Patch::Drop(component))
    }

    pub fn settled(&mut self) -> Result<(), ShapeError> {
        match self.removal {
            Some(_) => Err(self.fail(TranslateError::Internal)),
            None => Ok(()),
        }
    }

    pub fn text(&mut self, token: Token<'a>, hovers: &Hovers) -> Result<(), ShapeError> {
        let field = self.field(token.at, token.rest)?;
        let dropped = hovers
            .text(self.editor, &field)
            .map_err(|error| self.fail(error))?;
        self.count(dropped);
        Ok(())
    }

    pub fn holder(
        &mut self,
        walk: WireCheck<'_>,
        root: NodeId,
        input: &mut &'a [u8],
        level: u32,
        mut patch: impl FnMut(
            &mut StackSplice<'_, 'a, 'e>,
            &mut &'a [u8],
            u32,
        ) -> Result<(), ShapeError>,
    ) -> Result<(), ShapeError> {
        let mut checked = *input;
        walk.value(root, &mut checked, level, &mut CheckOnly)?;
        match walk.node(root) {
            Some(Shape::Stack) => self.nested(StackForm::Template, input, level, &mut patch),
            Some(Shape::List { single, .. }) => {
                let count = holder_count(input)?;
                let stack = single.nested_level(count, level);
                (0..count)
                    .try_for_each(|_| self.nested(StackForm::Template, input, stack, &mut patch))
            }
            Some(Shape::Slots { .. }) => {
                let count = holder_count(input)?;
                let stack = level.saturating_add(2);
                for _ in 0..count {
                    let (present, rest) = input.split_first().ok_or(ShapeError::UnexpectedEnd)?;
                    *input = rest;
                    if *present != 0 {
                        self.nested(StackForm::Template, input, stack, &mut patch)?;
                    }
                }
                Ok(())
            }
            _ => Err(self.fail(TranslateError::Internal)),
        }
    }

    #[must_use]
    pub fn source(&self) -> &'a [u8] {
        self.source
    }

    pub fn nested(
        &mut self,
        form: StackForm,
        input: &mut &'a [u8],
        level: u32,
        patch: &mut impl FnMut(
            &mut StackSplice<'_, 'a, 'e>,
            &mut &'a [u8],
            u32,
        ) -> Result<(), ShapeError>,
    ) -> Result<(), ShapeError> {
        let mut inner = StackSplice {
            editor: &mut *self.editor,
            remaps: self.remaps,
            holders: self.holders,
            counter: &mut *self.counter,
            table: self.table,
            source: input,
            item: None,
            defaults: Defaults::default(),
            removal: None,
        };
        let spliced = splice_stack(&mut inner, form, input, |core, input| {
            patch(core, input, level.saturating_add(1))
        });
        spliced.map_err(|error| self.fail(error))
    }

    fn set_item(&mut self, item: i32) {
        self.item = u32::try_from(item).ok();
        self.defaults = Defaults::of(self.table, self.item);
    }

    fn finish(
        &mut self,
        walked: Result<(), ShapeError>,
        rest: &'a [u8],
    ) -> Result<(), TranslateError> {
        self.editor.settle(walked)?;
        let end = self.editor.between(rest, rest)?;
        self.defaults
            .close(self.editor, self.holders, &end)
            .map_err(|_| TranslateError::Internal)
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
            let remap = self.core.remaps.item;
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
        let items = self.core.remaps.item;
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
                let source = self.core.source;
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
            Hop::Down => component_down(self.core.remaps, source),
            Hop::Up => (source == u32::from(older::data_component_type::SWING_ANIMATION))
                .then_some(u32::from(newer::data_component_type::ATTACK_ANIMATION))
                .or_else(|| self.core.remaps.data_component_type.get(source)),
        };
        let Some(target) = mapped else {
            let removable =
                self.hop == Hop::Down || source == u32::from(older::data_component_type::MAP_COLOR);
            return if removable {
                Ok(Patch::Drop(raw))
            } else {
                Err(self.core.fail(TranslateError::MissingMapping {
                    domain: self.core.remaps.data_component_type.domain(),
                    id: source,
                }))
            };
        };
        if self.hop == Hop::Down {
            self.core.defaults.mention(target);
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
            Hop::Down => self.core.text(token, &body::HOVERS),
            Hop::Up => Ok(()),
        }
    }
}

pub fn slot_display(
    rules: &StackRules,
    stacks: &mut Stacks<'_>,
    e: &mut Editor<'_, '_>,
    depth: u32,
) -> Result<(), TranslateError> {
    let depth = depth
        .checked_sub(1)
        .ok_or(TranslateError::Budget(BudgetKind::Nesting))?;
    let kind_field = e.read::<VarInt>()?;
    let kind = u16::try_from(kind_field.value().0)
        .ok()
        .and_then(SlotDisplayType::from_protocol_id)
        .ok_or(MALFORMED)?;
    if kind == SlotDisplayType::OnlyWithComponent {
        slot_display(rules, stacks, e, depth)?;
        let component = e.read::<VarInt>()?;
        let source = u32::try_from(component.value().0).map_err(|_| MALFORMED)?;
        let Some(mapped) = (rules.component)(stacks.remaps(), source) else {
            e.remove(&kind_field)?;
            e.remove(&component)?;
            stacks.count(1);
            return Ok(());
        };
        let mapped = i32::try_from(mapped).map_err(|_| TranslateError::Internal)?;
        if mapped != component.value().0 {
            e.replace(&component, &VarInt(mapped))?;
        }
        return Ok(());
    }
    if kind == SlotDisplayType::Tag {
        return match rules.tags {
            TagForm::Name => e.read::<&[u8]>().map(drop),
            TagForm::HolderSet => tag_display(stacks.remaps(), e, &kind_field),
        };
    }
    let nested = match kind {
        SlotDisplayType::Empty | SlotDisplayType::AnyFuel | SlotDisplayType::Tag => 0,
        SlotDisplayType::WithAnyPotion | SlotDisplayType::OnlyWithComponent => 1,
        SlotDisplayType::Item => return e.map_var_int(&stacks.remaps().item).map(drop),
        SlotDisplayType::ItemStack => return (rules.template)(stacks, e),
        SlotDisplayType::Dyed | SlotDisplayType::SmithingTrim | SlotDisplayType::WithRemainder => 2,
        SlotDisplayType::Composite => e.read::<VarInt>()?.value().0,
    };
    for _ in 0..nested {
        slot_display(rules, stacks, e, depth)?;
    }
    match kind {
        SlotDisplayType::SmithingTrim => e.trim_pattern_holder(),
        _ => Ok(()),
    }
}

fn tag_display<'a>(
    down: &Remaps,
    e: &mut Editor<'a, '_>,
    kind: &Part<'a, VarInt>,
) -> Result<(), TranslateError> {
    let listed_field = e.read::<VarInt>()?;
    let listed = listed_field.value().0;
    if listed == 0 {
        e.remove(&listed_field)?;
        return e.read::<&[u8]>().map(drop);
    }
    if listed < 0 {
        return Err(MALFORMED);
    }
    let items = listed.checked_sub(1).ok_or(MALFORMED)?;
    let composite = i32::from(SlotDisplayType::Composite.id().number());
    e.replace(kind, &VarInt(composite))?;
    e.replace(&listed_field, &VarInt(items))?;
    let item = VarInt(i32::from(SlotDisplayType::Item.id().number()));
    for _ in 0..items {
        let here = e.here();
        e.insert(&here, &item)?;
        e.map_var_int(&down.item)?;
    }
    Ok(())
}
