use alloc::vec::Vec;
use mcrs_minecraft_protocol::Encode;
use mcrs_minecraft_protocol::VarInt;

use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_shape::CheckOnly;
use mcrs_minecraft_item_shape::Field;
use mcrs_minecraft_item_shape::IdForm;
use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_item_shape::NodeId;
use mcrs_minecraft_item_shape::Shape;
use mcrs_minecraft_item_shape::ShapeError;
use mcrs_minecraft_item_shape::Single;
use mcrs_minecraft_item_shape::Tag;
use mcrs_minecraft_item_shape::Token;
use mcrs_minecraft_item_shape::WireCheck;
use mcrs_minecraft_nbt::MAX_DEPTH;
use mcrs_minecraft_nbt::split_wire_below;
use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_protocol::nbt::without_nbt_budget;

use mcrs_minecraft_protocol_translation_core::Cursor;
use mcrs_minecraft_protocol_translation_core::HolderId;
use mcrs_minecraft_protocol_translation_core::Hovers;
use mcrs_minecraft_protocol_translation_core::Malformed;
use mcrs_minecraft_protocol_translation_core::Mark;
use mcrs_minecraft_protocol_translation_core::Remaps;
use mcrs_minecraft_protocol_translation_core::TranslateError;
use mcrs_minecraft_protocol_translation_core::entry;
use mcrs_minecraft_protocol_translation_core::read_var_int;

use crate::data::REMOVED_DEFAULTS;
use crate::data::registry_ids::v776 as older;
use crate::data::registry_ids::v777 as newer;
use crate::default_patch::DefaultPatch;
use crate::default_patch::Defaults;
use crate::default_patch::RemovedDefault;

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
    pub(crate) dropped: &'s mut u64,
}

impl<'s> Stacks<'s> {
    #[must_use]
    pub fn new(remaps: &'s Remaps, holders: &'s [HolderId], dropped: &'s mut u64) -> Self {
        Self {
            remaps,
            holders,
            dropped,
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

    pub fn count_drop(&mut self) {
        self.count_drops(1);
    }

    pub fn count_drops(&mut self, count: u64) {
        *self.dropped = self.dropped.saturating_add(count);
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

pub type StackWalk = fn(&mut Stacks<'_>, &mut Cursor<'_, '_>) -> Result<(), TranslateError>;

pub type RequiredWalk =
    fn(&mut Stacks<'_>, &mut Cursor<'_, '_>, &mut Vec<u8>) -> Result<(), TranslateError>;

pub struct StackRules {
    pub stack: StackWalk,
    pub template: StackWalk,
    pub required: RequiredWalk,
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

pub fn splice_stack<'c, 'a, 'o>(
    splice: &mut StackSplice<'c, 'a, 'o>,
    form: StackForm,
    patch: impl FnOnce(&mut StackSplice<'c, 'a, 'o>, &mut &'a [u8]) -> Result<(), ShapeError>,
) -> Result<(), TranslateError> {
    let mut rest = splice.source;
    let input = &mut rest;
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

pub fn splice_required(
    stacks: &mut Stacks<'_>,
    defaults: &'static [DefaultPatch],
    cursor: &mut Cursor<'_, '_>,
    scratch: &mut Vec<u8>,
    patch: impl for<'c, 'a, 'o> FnOnce(
        &mut StackSplice<'c, 'a, 'o>,
        &mut &'a [u8],
    ) -> Result<(), ShapeError>,
) -> Result<(), TranslateError> {
    let mut peek = cursor.rest();
    let listed = stack_var_int(&mut peek)?;
    scratch.clear();
    VarInt(listed)
        .encode(&mut *scratch)
        .map_err(|_| TranslateError::Internal)?;
    scratch.push(0);
    scratch.extend_from_slice(peek);
    let at = cursor.at();
    let mut source = cursor.source(scratch);
    let start = source.mark();
    let mut splice = StackSplice::new(stacks, defaults, &mut source);
    let mut rest: &[u8] = scratch;
    let walked = patch(&mut splice, &mut rest);
    splice.finish(walked, rest)?;
    source.remove_marker(start)?;
    let consumed = scratch
        .len()
        .checked_sub(rest.len())
        .and_then(|used| used.checked_sub(1))
        .ok_or(TranslateError::Internal)?;
    let after = cursor.rest().get(consumed..).ok_or_else(malformed)?;
    cursor.seek(after)?;
    cursor.cut(at)
}

pub struct StackSplice<'c, 'a, 'o> {
    cursor: &'c mut Cursor<'a, 'o>,
    remaps: &'c Remaps,
    holders: &'c [HolderId],
    dropped: &'c mut u64,
    table: &'static [DefaultPatch],
    source: &'a [u8],
    item: Option<u32>,
    defaults: Defaults<Mark>,
}

impl<'c, 'a, 'o> StackSplice<'c, 'a, 'o> {
    #[must_use]
    pub fn new(
        stacks: &'c mut Stacks<'_>,
        table: &'static [DefaultPatch],
        cursor: &'c mut Cursor<'a, 'o>,
    ) -> Self {
        Self {
            source: cursor.rest(),
            cursor,
            remaps: stacks.remaps,
            holders: stacks.holders,
            dropped: &mut *stacks.dropped,
            table,
            item: None,
            defaults: Defaults::default(),
        }
    }

    #[must_use]
    pub fn remaps(&self) -> &'c Remaps {
        self.remaps
    }

    #[must_use]
    pub fn source(&self) -> &'a [u8] {
        self.source
    }

    pub fn cursor(&mut self) -> &mut Cursor<'a, 'o> {
        self.cursor
    }

    pub fn count_drops(&mut self, count: u64) {
        *self.dropped = self.dropped.saturating_add(count);
    }

    #[must_use]
    pub fn has_default(&self, component: u16) -> bool {
        self.item
            .is_some_and(|item| RemovedDefault::has(&REMOVED_DEFAULTS, component, item))
    }

    pub fn fail(&mut self, error: TranslateError) -> ShapeError {
        self.cursor.stash(error)
    }

    pub fn flush(&mut self, to: &'a [u8]) -> Result<(), ShapeError> {
        self.cursor.seek(to).map_err(|error| self.fail(error))?;
        self.cursor.mark();
        Ok(())
    }

    pub fn skip(&mut self, to: &'a [u8]) -> Result<(), ShapeError> {
        let at = self.cursor.at();
        let skipped = self.cursor.seek(to).and_then(|()| self.cursor.cut(at));
        skipped.map_err(|error| self.fail(error))
    }

    pub fn replace(
        &mut self,
        from: &'a [u8],
        to: &'a [u8],
        bytes: &[u8],
    ) -> Result<(), ShapeError> {
        self.flush(from)?;
        self.write(bytes)?;
        self.skip(to)
    }

    pub fn write(&mut self, bytes: &[u8]) -> Result<(), ShapeError> {
        self.cursor.put(bytes).map_err(|error| self.fail(error))
    }

    pub fn put(&mut self, value: u32) -> Result<(), ShapeError> {
        let written = i32::try_from(value)
            .map_err(|_| TranslateError::Internal)
            .and_then(|value| self.cursor.put_encoded(&VarInt(value)));
        written.map_err(|error| self.fail(error))
    }

    pub fn entry(
        &mut self,
        table: NameTable,
        id: i32,
        form: IdForm,
        token: Token<'a>,
    ) -> Result<i32, ShapeError> {
        entry(self.cursor, self.remaps, table, id, form, token)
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
            self.flush(token.at)?;
            self.put(target)?;
            self.skip(token.rest)?;
        }
        Ok(())
    }

    pub fn hold(&mut self, count: Token<'a>) -> Result<Mark, ShapeError> {
        self.flush(count.at)?;
        let mark = self.cursor.mark();
        self.flush(count.rest)?;
        let body = self.cursor.mark();
        self.defaults.hold(mark, body);
        Ok(mark)
    }

    pub fn recount(&mut self, mark: Mark, count: u32) -> Result<(), ShapeError> {
        if self.defaults.recount(mark, count) {
            return Ok(());
        }
        self.cursor
            .set_var_int(mark, count)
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
            let id = read_var_int(input).map_err(|error| self.fail(error))?;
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
        self.flush(at)?;
        let encoded = self.cursor.put_encoded(&compound);
        encoded.map_err(|error| self.fail(error))?;
        self.skip(input)?;
        Ok(())
    }

    pub fn text(&mut self, token: Token<'a>, hovers: &Hovers) -> Result<(), ShapeError> {
        self.flush(token.at)?;
        let dropped = hovers.text(self.cursor).map_err(|error| self.fail(error))?;
        self.count_drops(dropped);
        Ok(())
    }

    pub fn holder(
        &mut self,
        walk: WireCheck<'_>,
        root: NodeId,
        input: &mut &'a [u8],
        level: u32,
        mut patch: impl FnMut(
            &mut StackSplice<'_, 'a, 'o>,
            &mut &'a [u8],
            u32,
        ) -> Result<(), ShapeError>,
    ) -> Result<(), ShapeError> {
        let mut checked = *input;
        walk.value(root, &mut checked, level, &mut CheckOnly)?;
        match walk.node(root) {
            Some(Shape::Stack) => self.nested(input, level, &mut patch),
            Some(Shape::List { single, .. }) => {
                let count = holder_count(input)?;
                let stack = match single {
                    Single::Bare if count == 1 => level,
                    Single::Bare | Single::List => level.saturating_add(1),
                };
                (0..count).try_for_each(|_| self.nested(input, stack, &mut patch))
            }
            Some(Shape::Slots { .. }) => {
                let count = holder_count(input)?;
                let stack = level.saturating_add(2);
                for _ in 0..count {
                    let (present, rest) = input.split_first().ok_or(ShapeError::UnexpectedEnd)?;
                    *input = rest;
                    if *present != 0 {
                        self.nested(input, stack, &mut patch)?;
                    }
                }
                Ok(())
            }
            _ => Err(self.fail(TranslateError::Internal)),
        }
    }

    fn nested(
        &mut self,
        input: &mut &'a [u8],
        level: u32,
        patch: &mut impl FnMut(
            &mut StackSplice<'_, 'a, 'o>,
            &mut &'a [u8],
            u32,
        ) -> Result<(), ShapeError>,
    ) -> Result<(), ShapeError> {
        self.flush(input)?;
        let mut inner = StackSplice {
            source: self.cursor.rest(),
            cursor: &mut *self.cursor,
            remaps: self.remaps,
            holders: self.holders,
            dropped: &mut *self.dropped,
            table: self.table,
            item: None,
            defaults: Defaults::default(),
        };
        let spliced = splice_stack(&mut inner, StackForm::Template, |core, input| {
            patch(core, input, level.saturating_add(1))
        });
        spliced.map_err(|error| self.fail(error))?;
        *input = self.cursor.rest();
        Ok(())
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
        self.cursor.settle(walked)?;
        self.cursor.seek(rest)?;
        self.defaults
            .close(self.cursor, self.holders)
            .map_err(|_| TranslateError::Internal)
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
    let (pots, trim, instrument, nbt) = match hop {
        Hop::Down => (
            newer::data_component_type::POT_DECORATIONS,
            newer::data_component_type::TRIM,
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
    let count = read_var_int(input).map_err(|_| ShapeError::Malformed)?;
    u32::try_from(count).map_err(|_| ShapeError::Malformed)
}

pub(crate) fn stack_var_int(input: &mut &[u8]) -> Result<i32, TranslateError> {
    read_var_int(input).map_err(|_| malformed())
}

pub(crate) const fn malformed() -> TranslateError {
    TranslateError::Malformed(Malformed::Stack)
}
