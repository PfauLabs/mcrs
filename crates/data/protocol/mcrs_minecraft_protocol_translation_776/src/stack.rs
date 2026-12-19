use alloc::vec::Vec;
use mcrs_minecraft_protocol::Encode;
use mcrs_minecraft_protocol::VarInt;

use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_shape::CheckOnly;
use mcrs_minecraft_item_shape::Cut;
use mcrs_minecraft_item_shape::Field;
use mcrs_minecraft_item_shape::IdForm;
use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_item_shape::NodeId;
use mcrs_minecraft_item_shape::Patch;
use mcrs_minecraft_item_shape::Shape;
use mcrs_minecraft_item_shape::ShapeError;
use mcrs_minecraft_item_shape::ShapeTable;
use mcrs_minecraft_item_shape::Single;
use mcrs_minecraft_item_shape::Tag;
use mcrs_minecraft_item_shape::Token;
use mcrs_minecraft_item_shape::WireCheck;
use mcrs_minecraft_item_shape::WireSink;
use mcrs_minecraft_item_shape::{SHAPES_776, SHAPES_777};
use mcrs_minecraft_item_stack_wire::scan_wire;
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

use crate::block_entity;
use crate::body;
use crate::data::DEFAULT_PATCHES;
use crate::data::REMOVED_DEFAULTS;
use crate::data::registry_ids::v776 as older;
use crate::data::registry_ids::v777 as newer;
use crate::default_patch::DefaultPatch;
use crate::default_patch::Defaults;
use crate::default_patch::RemovedDefault;

pub(crate) const STACK_COMPONENTS_LEVEL: u32 = 2;
const POTION_COMPOUND_TAG: u8 = 10;
const NBT_END: u8 = 0;
pub(crate) const NBT_COMPOUND: u8 = 10;
const NBT_STRING: u8 = 8;
const NBT_LIST: u8 = 9;
const POTIONS: &[u8] = b"potions";
const EFFECTS: &[u8] = b"effects";
const POT_SIDES: usize = 4;
pub(crate) const MIN_USE_SECONDS: f32 = 0.05;
const TRIM_PALETTE_PREFIX: &str = "minecraft:trim/";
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

pub static RULES_776: StackRules = StackRules {
    stack: down,
    template: template_down,
    required: |stacks, cursor, scratch| {
        splice_required(stacks, &DEFAULT_PATCHES, cursor, scratch, |core, input| {
            patch(&SHAPES_777, input, &mut Splice::new(Hop::Down, core))
        })
    },
    component: component_down,
    tags: TagForm::HolderSet,
    advancement: AdvancementPosition::AfterRequirements,
    hovers: &body::HOVERS,
};

pub fn down(stacks: &mut Stacks<'_>, cursor: &mut Cursor<'_, '_>) -> Result<(), TranslateError> {
    let mut probe = cursor.rest();
    scan_wire(&SHAPES_777, &mut probe, &mut |_, _| {}, &mut |_| {})
        .map_err(TranslateError::from)?;
    translate(Hop::Down, StackForm::Stack, stacks, cursor)
}

pub fn template_down(
    stacks: &mut Stacks<'_>,
    cursor: &mut Cursor<'_, '_>,
) -> Result<(), TranslateError> {
    translate(Hop::Down, StackForm::Template, stacks, cursor)
}

pub fn up(stacks: &mut Stacks<'_>, cursor: &mut Cursor<'_, '_>) -> Result<(), TranslateError> {
    let start = cursor.mark();
    translate(Hop::Up, StackForm::Stack, stacks, cursor)?;
    let mut rest = cursor.written_since(start);
    scan_wire(&SHAPES_777, &mut rest, &mut |_, _| {}, &mut |_| {}).map_err(TranslateError::from)?;
    if rest.is_empty() {
        Ok(())
    } else {
        Err(malformed())
    }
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

fn translate(
    hop: Hop,
    form: StackForm,
    stacks: &mut Stacks<'_>,
    cursor: &mut Cursor<'_, '_>,
) -> Result<(), TranslateError> {
    let (defaults, shapes): (&'static [DefaultPatch], _) = match hop {
        Hop::Down => (&DEFAULT_PATCHES, SHAPES_777),
        Hop::Up => (&[], SHAPES_776),
    };
    let mut core = StackSplice::new(stacks, defaults, cursor);
    splice_stack(&mut core, form, |core, input| {
        patch(&shapes, input, &mut Splice::new(hop, core))
    })
}

fn patch<'a>(
    shapes: &ShapeTable<'_>,
    input: &mut &'a [u8],
    splice: &mut Splice<'_, '_, 'a, '_>,
) -> Result<(), ShapeError> {
    shapes.patch(input, STACK_COMPONENTS_LEVEL, splice)
}

struct Splice<'s, 'c, 'a, 'o> {
    core: &'s mut StackSplice<'c, 'a, 'o>,
    hop: Hop,
    cut_predicates: u32,
}

impl<'s, 'c, 'a, 'o> Splice<'s, 'c, 'a, 'o> {
    fn new(hop: Hop, core: &'s mut StackSplice<'c, 'a, 'o>) -> Self {
        Self {
            core,
            hop,
            cut_predicates: 0,
        }
    }

    fn put_text(&mut self, parts: &[&str]) -> Result<(), ShapeError> {
        let length = parts.iter().map(|part| part.len()).sum::<usize>();
        let length = u32::try_from(length).map_err(|_| self.core.fail(TranslateError::Internal))?;
        self.core.put(length)?;
        for part in parts {
            self.core.write(part.as_bytes())?;
        }
        Ok(())
    }

    fn read_text(&mut self, input: &mut &'a [u8]) -> Result<&'a str, ShapeError> {
        let length = read_var_int(input).map_err(|error| self.core.fail(error))?;
        let length = usize::try_from(length).map_err(|_| self.core.fail(malformed()))?;
        let (text, rest) = input
            .split_at_checked(length)
            .ok_or_else(|| self.core.fail(malformed()))?;
        *input = rest;
        core::str::from_utf8(text).map_err(|_| self.core.fail(malformed()))
    }

    fn read_count(&mut self, input: &mut &'a [u8]) -> Result<u32, ShapeError> {
        let count = read_var_int(input).map_err(|error| self.core.fail(error))?;
        u32::try_from(count).map_err(|_| self.core.fail(malformed()))
    }

    fn special(&self, component: ComponentType) -> Option<Special> {
        special(self.hop, component)
    }

    fn pots_down(
        &mut self,
        walk: WireCheck<'_>,
        root: NodeId,
        input: &mut &'a [u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        let Some(Shape::Record { fields, .. }) = walk.node(root) else {
            return Err(self.core.fail(TranslateError::Internal));
        };
        let brick = older::item::BRICK;
        let sides =
            u32::try_from(fields.len()).map_err(|_| self.core.fail(TranslateError::Internal))?;
        self.core.flush(input)?;
        self.core.put(sides)?;
        let inner = level.saturating_add(1);
        for field in *fields {
            let Some(Shape::Optional(stack)) = walk.node(field.shape) else {
                return Err(self.core.fail(TranslateError::Internal));
            };
            let (present, rest) = input.split_first().ok_or(ShapeError::UnexpectedEnd)?;
            *input = rest;
            if *present == 0 {
                self.core.put(brick)?;
                continue;
            }
            let mut peek = *input;
            let item = read_var_int(&mut peek).map_err(|error| self.core.fail(error))?;
            let remap = self.core.remaps().item;
            let target = u32::try_from(item)
                .map_err(|_| self.core.fail(malformed()))
                .and_then(|item| remap.map(item).map_err(|error| self.core.fail(error)))?;
            self.core.put(target)?;
            if !plain_side(input).map_err(|error| self.core.fail(error))? {
                self.core.count_drops(1);
            }
            walk.value(*stack, input, inner, &mut CheckOnly)?;
        }
        self.core.skip(input)?;
        Ok(())
    }

    fn pots_up(&mut self, input: &mut &'a [u8]) -> Result<(), ShapeError> {
        let listed = usize::try_from(self.read_count(input)?)
            .map_err(|_| self.core.fail(TranslateError::Internal))?;
        if listed > POT_SIDES {
            return Err(self.core.fail(malformed()));
        }
        let brick = older::item::BRICK;
        let items = self.core.remaps().item;
        for side in 0..POT_SIDES {
            let id = if side < listed {
                self.read_count(input)?
            } else {
                brick
            };
            let target = items.map(id).map_err(|error| self.core.fail(error))?;
            self.core.write(&[1])?;
            self.core.put(target)?;
            self.core.put(1)?;
            self.core.put(0)?;
            self.core.put(0)?;
        }
        self.core.skip(input)?;
        Ok(())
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
            let Some(Shape::EntryOrInline {
                inline: Some(inline),
                ..
            }) = walk.node(material.shape)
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
            walk.fields(core::slice::from_ref(description), input, level, self)?;
        }
        walk.fields(rest, input, level, self)
    }

    fn trim_material(&mut self, at: &'a [u8], input: &mut &'a [u8]) -> Result<(), ShapeError> {
        match self.hop {
            Hop::Down => {
                let palette = self.read_text(input)?;
                let path = palette.split_once(':').map_or(palette, |(_, path)| path);
                let asset = path.rsplit_once('/').map_or(path, |(_, name)| name);
                self.core.flush(at)?;
                self.core.write(&[0])?;
                self.put_text(&[asset])?;
                if DARKER_TRIM_ASSETS.contains(&asset) {
                    self.core.put(1)?;
                    self.put_text(&["minecraft:", asset])?;
                    self.put_text(&[asset, "_darker"])?;
                } else {
                    self.core.put(0)?;
                }
                self.core.skip(input)?;
            }
            Hop::Up => {
                let asset = self.read_text(input)?;
                for _ in 0..self.read_count(input)? {
                    self.read_text(input)?;
                    self.read_text(input)?;
                }
                self.core.flush(at)?;
                self.core.write(&[0])?;
                self.put_text(&[TRIM_PALETTE_PREFIX, asset])?;
                self.core.skip(input)?;
            }
        }
        Ok(())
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
                if read_var_int(&mut removed).map_err(|error| self.core.fail(error))? != 0 {
                    self.core.count_drops(1);
                }
                self.core.replace(at, input, &[])?;
                walk.fields(core::slice::from_ref(description), input, level, self)
            }
            (Hop::Up, [sound, duration, range, description]) => {
                walk.fields(&[*sound, *duration, *range], input, level, self)?;
                self.core.replace(input, input, &[0])?;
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
        match self.hop {
            Hop::Down => {
                let Some((diameter, particles)) = fields.split_first() else {
                    return Err(self.core.fail(TranslateError::Internal));
                };
                walk.fields(core::slice::from_ref(diameter), input, level, self)?;
                let at = *input;
                walk.fields(particles, input, level, &mut CheckOnly)?;
                if at.first() == Some(&0) {
                    self.core.count_drops(1);
                }
                self.core.replace(at, input, &[])
            }
            Hop::Up => {
                walk.fields(fields, input, level, self)?;
                self.core.replace(input, input, &[1])
            }
        }
    }

    fn potion_predicate(&mut self, id: i32, token: Token<'a>) -> Result<i32, ShapeError> {
        let mut after = token.rest;
        let span =
            mcrs_minecraft_nbt::split_wire(&mut after).map_err(|_| self.core.fail(malformed()))?;
        match self.hop {
            Hop::Down => match potions(span) {
                Err(()) => return Err(self.core.fail(malformed())),
                Ok(PotionPredicate {
                    potions: Some((tag, payload)),
                    effects,
                }) => {
                    self.core.flush(token.rest)?;
                    self.core.write(&[tag])?;
                    self.core.write(payload)?;
                    if effects {
                        self.core.count_drops(1);
                    }
                }
                Ok(PotionPredicate { potions: None, .. }) => {
                    let offset = self.core.source().len().checked_sub(token.at.len());
                    let from = offset
                        .and_then(|offset| offset.checked_sub(1))
                        .and_then(|offset| self.core.source().get(offset..));
                    let Some(from) = from else {
                        return Err(self.core.fail(TranslateError::Internal));
                    };
                    self.core.flush(from)?;
                    self.core.count_drops(1);
                    self.cut_predicates = self.cut_predicates.saturating_add(1);
                }
            },
            Hop::Up => {
                let (tag, payload) = match span.split_first() {
                    Some((&tag, payload)) if tag == NBT_STRING || tag == NBT_LIST => (tag, payload),
                    _ => return Err(self.core.fail(malformed())),
                };
                self.core.flush(token.rest)?;
                self.core.write(&[POTION_COMPOUND_TAG])?;
                self.core.write(&[tag])?;
                let name = u16::try_from(POTIONS.len())
                    .map_err(|_| self.core.fail(TranslateError::Internal))?;
                self.core.write(&name.to_be_bytes())?;
                self.core.write(POTIONS)?;
                self.core.write(payload)?;
                self.core.write(&[NBT_END])?;
            }
        }
        self.core.skip(after)?;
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
                .replace(at, input, &MIN_USE_SECONDS.to_be_bytes())?;
            self.core.count_drops(1);
        }
        Ok(())
    }
}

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

impl<'a> WireSink<'a> for Splice<'_, '_, 'a, '_> {
    type Mark = Mark;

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
        match (self.special(component), self.hop) {
            (Some(Special::PotDecorations), Hop::Down) => self.pots_down(walk, root, input, level),
            (Some(Special::PotDecorations), Hop::Up) => {
                self.core.flush(input)?;
                self.pots_up(input)
            }
            (Some(Special::Trim), _) => self.trim(walk, root, input, level),
            (Some(Special::Instrument), _) => self.instrument(walk, root, input, level),
            (Some(Special::ConsumeEffects), _) => self.consume_effects(walk, root, input, level),
            (Some(Special::MapDecorations), _) => {
                self.core
                    .rewrite_nbt(walk, root, input, level, body::map_decorations)
            }
            (Some(Special::NbtData), Hop::Down) => {
                let mut dropped = 0;
                self.core
                    .rewrite_nbt(walk, root, input, level, |compound| {
                        dropped = block_entity::down(compound);
                    })?;
                self.core.count_drops(dropped);
                Ok(())
            }
            (Some(Special::NbtData), Hop::Up) => {
                self.core
                    .rewrite_nbt(walk, root, input, level, block_entity::up)
            }
            (Some(Special::Holder), _) => {
                self.core
                    .holder(walk, root, input, level, |core, input, level| {
                        SHAPES_777.patch(input, level, &mut Splice::new(Hop::Down, core))
                    })
            }
            (None, _) => walk.value(root, input, level, self),
        }
    }

    fn hold(&mut self, count: Token<'a>) -> Result<Mark, ShapeError> {
        self.core.hold(count)
    }

    fn recount(&mut self, mark: Mark, count: u32) -> Result<(), ShapeError> {
        let cut = core::mem::take(&mut self.cut_predicates);
        let count = count
            .checked_sub(cut)
            .ok_or_else(|| self.core.fail(TranslateError::Internal))?;
        self.core.recount(mark, count)
    }

    fn cut(&mut self, from: &'a [u8], to: &'a [u8], kind: Cut) -> Result<(), ShapeError> {
        let counted = match (kind, self.hop) {
            (Cut::Removal(ComponentType(component)), Hop::Down) => self.core.has_default(component),
            _ => true,
        };
        if counted {
            self.core.count_drops(1);
        }
        self.core.replace(from, to, &[])
    }

    fn text(&mut self, token: Token<'a>) -> Result<(), ShapeError> {
        match self.hop {
            Hop::Down => self.core.text(token, &body::HOVERS),
            Hop::Up => Ok(()),
        }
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
