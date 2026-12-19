use alloc::vec::Vec;
use mcrs_minecraft_protocol::Encode;
use mcrs_minecraft_protocol::VarInt;

use crate::data::registry_ids::v778 as registry;
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_shape::CheckOnly;
use mcrs_minecraft_item_shape::Cut;
use mcrs_minecraft_item_shape::Field;
use mcrs_minecraft_item_shape::IdForm;
use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_item_shape::NodeId;
use mcrs_minecraft_item_shape::Patch;
use mcrs_minecraft_item_shape::SHAPES_777;
use mcrs_minecraft_item_shape::Shape;
use mcrs_minecraft_item_shape::ShapeError;
use mcrs_minecraft_item_shape::Token;
use mcrs_minecraft_item_shape::WireCheck;
use mcrs_minecraft_item_shape::WireSink;
use mcrs_minecraft_item_shape::shapes::SHAPES;
use mcrs_minecraft_item_stack_wire::scan_wire;

use mcrs_minecraft_protocol_translation_core::Cursor;
use mcrs_minecraft_protocol_translation_core::MAX_HASHED_ENTRIES;
use mcrs_minecraft_protocol_translation_core::Malformed;
use mcrs_minecraft_protocol_translation_core::Mark;
use mcrs_minecraft_protocol_translation_core::Remap;
use mcrs_minecraft_protocol_translation_core::Remaps;
use mcrs_minecraft_protocol_translation_core::TranslateError;
use mcrs_minecraft_protocol_translation_core::entry;
use mcrs_minecraft_protocol_translation_core::read_var_int;

use crate::configuration::HOVERS;

const STACK_COMPONENTS_LEVEL: u32 = 2;
const TOOLTIP_DISPLAY: ComponentType =
    ComponentType(registry::data_component_type::TOOLTIP_DISPLAY);
const CONSUMABLE: ComponentType = ComponentType(registry::data_component_type::CONSUMABLE);
const EQUIPPABLE: ComponentType = ComponentType(registry::data_component_type::EQUIPPABLE);

pub(crate) fn stack_down(
    remaps: &Remaps,
    cursor: &mut Cursor<'_, '_>,
    degraded: &mut u64,
) -> Result<(), TranslateError> {
    let mut probe = cursor.rest();
    scan_wire(&SHAPES, &mut probe, &mut |_, _| {}, &mut |_| {}).map_err(TranslateError::from)?;
    translate(Hop::Down, Layout::Stack, remaps, cursor, degraded)
}

pub(crate) fn template_down(
    remaps: &Remaps,
    cursor: &mut Cursor<'_, '_>,
    degraded: &mut u64,
) -> Result<(), TranslateError> {
    translate(Hop::Down, Layout::Template, remaps, cursor, degraded)
}

pub(crate) fn cost_down(
    remaps: &Remaps,
    c: &mut Cursor<'_, '_>,
    degraded: &mut u64,
) -> Result<(), TranslateError> {
    let at = c.at();
    let mut input = c.rest();
    let id = u32::try_from(stack_var_int(&mut input)?).map_err(|_| malformed())?;
    let mapped = i32::try_from(remaps.item.map(id)?).map_err(|_| TranslateError::Internal)?;
    let count = stack_var_int(&mut input)?;
    let listed = stack_var_int(&mut input)?;
    let entries = input;
    for _ in 0..u32::try_from(listed).map_err(|_| malformed())? {
        let raw = stack_var_int(&mut input)?;
        let component = u16::try_from(raw)
            .map(ComponentType)
            .map_err(|_| malformed())?;
        SHAPES
            .check(
                component,
                &mut input,
                STACK_COMPONENTS_LEVEL.saturating_add(1),
            )
            .map_err(TranslateError::from)?;
    }
    let span = entries
        .len()
        .checked_sub(input.len())
        .and_then(|used| entries.get(..used))
        .ok_or(TranslateError::Internal)?;
    c.seek(input)?;
    c.cut(at)?;
    c.put_encoded(&VarInt(mapped))?;
    c.put_encoded(&VarInt(count))?;
    let mut patch = Vec::with_capacity(span.len().saturating_add(6));
    VarInt(listed)
        .encode(&mut patch)
        .map_err(|_| TranslateError::Internal)?;
    patch.push(0);
    patch.extend_from_slice(span);
    let mut rest = patch.as_slice();
    let mut cursor = c.source(rest);
    let values = cursor.mark();
    let mut splice = Splice::new(Hop::Down, remaps, &mut cursor, degraded);
    let walked = SHAPES.patch(&mut rest, STACK_COMPONENTS_LEVEL, &mut splice);
    splice.finish(walked, rest)?;
    cursor.remove_marker(values)
}

pub(crate) fn stack_up(remaps: &Remaps, cursor: &mut Cursor<'_, '_>) -> Result<(), TranslateError> {
    let start = cursor.mark();
    translate(Hop::Up, Layout::Stack, remaps, cursor, &mut 0)?;
    let mut rest = cursor.written_since(start);
    scan_wire(&SHAPES, &mut rest, &mut |_, _| {}, &mut |_| {}).map_err(TranslateError::from)?;
    if rest.is_empty() {
        Ok(())
    } else {
        Err(malformed())
    }
}

pub(crate) fn hashed_stack_up(
    remaps: &Remaps,
    input: &mut &[u8],
    out: &mut Cursor<'_, '_>,
) -> Result<(), TranslateError> {
    let start = out.mark();
    let result = hashed(remaps, input, out);
    if result.is_err() {
        out.discard(start)?;
    }
    result
}

fn hashed(
    remaps: &Remaps,
    input: &mut &[u8],
    out: &mut Cursor<'_, '_>,
) -> Result<(), TranslateError> {
    remap_var_int(&remaps.item, input, out)?;
    let count = stack_var_int(input)?;
    out.put_encoded(&VarInt(count))?;
    for entries in [Entries::Hashed, Entries::Bare] {
        let size = stack_var_int(input)?;
        if !(0..=MAX_HASHED_ENTRIES).contains(&size) {
            return Err(malformed());
        }
        out.put_encoded(&VarInt(size))?;
        for _ in 0..size {
            remap_var_int(&remaps.data_component_type, input, out)?;
            if entries == Entries::Hashed {
                let (hash, rest) = input.split_first_chunk::<4>().ok_or(malformed())?;
                *input = rest;
                out.put(hash)?;
            }
        }
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Entries {
    Hashed,
    Bare,
}

fn remap_var_int(
    remap: &Remap,
    input: &mut &[u8],
    out: &mut Cursor<'_, '_>,
) -> Result<(), TranslateError> {
    let id = u32::try_from(stack_var_int(input)?).map_err(|_| malformed())?;
    let mapped = i32::try_from(remap.map(id)?).map_err(|_| TranslateError::Internal)?;
    out.put_encoded(&VarInt(mapped))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Hop {
    Down,
    Up,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Layout {
    Stack,
    Template,
}

fn translate(
    hop: Hop,
    layout: Layout,
    remaps: &Remaps,
    cursor: &mut Cursor<'_, '_>,
    degraded: &mut u64,
) -> Result<(), TranslateError> {
    let mut rest = cursor.rest();
    let input = &mut rest;
    let count = match layout {
        Layout::Stack => stack_var_int(input)?,
        Layout::Template => 1,
    };
    let mut splice = Splice::new(hop, remaps, cursor, degraded);
    let source_shapes = match hop {
        Hop::Down => SHAPES,
        Hop::Up => SHAPES_777,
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
            .and_then(|_| match layout {
                Layout::Stack => Ok(()),
                Layout::Template => stack_var_int(input)
                    .map(drop)
                    .map_err(|_| ShapeError::Malformed),
            })
            .and_then(|()| source_shapes.patch(input, STACK_COMPONENTS_LEVEL, &mut splice));
    }
    splice.finish(walked, input)
}

struct Splice<'c, 'a, 'o> {
    cursor: &'c mut Cursor<'a, 'o>,
    remaps: &'c Remaps,
    hop: Hop,
    empty_sound: Option<u32>,
    degraded: &'c mut u64,
}

impl<'c, 'a, 'o> Splice<'c, 'a, 'o> {
    fn new(
        hop: Hop,
        remaps: &'c Remaps,
        cursor: &'c mut Cursor<'a, 'o>,
        degraded: &'c mut u64,
    ) -> Self {
        let older = match hop {
            Hop::Down => remaps.sound_event.to(),
            Hop::Up => remaps.sound_event.from(),
        };
        Self {
            cursor,
            remaps,
            hop,
            empty_sound: older.empty_sound(),
            degraded,
        }
    }

    fn degrade(&mut self, count: u64) {
        if self.hop == Hop::Down {
            *self.degraded = self.degraded.saturating_add(count);
        }
    }

    fn finish(self, walked: Result<(), ShapeError>, rest: &'a [u8]) -> Result<(), TranslateError> {
        self.cursor.settle(walked)?;
        self.cursor.seek(rest)
    }

    fn fail(&mut self, error: TranslateError) -> ShapeError {
        self.cursor.stash(error)
    }

    fn replace(&mut self, from: &'a [u8], to: &'a [u8], bytes: &[u8]) -> Result<(), ShapeError> {
        let replaced = self.skip(from, to).and_then(|()| self.cursor.put(bytes));
        replaced.map_err(|error| self.fail(error))
    }

    fn put(&mut self, value: u32) -> Result<(), ShapeError> {
        let written = i32::try_from(value)
            .map_err(|_| TranslateError::Internal)
            .and_then(|value| self.cursor.put_encoded(&VarInt(value)));
        written.map_err(|error| self.fail(error))
    }

    fn skip(&mut self, from: &'a [u8], to: &'a [u8]) -> Result<(), TranslateError> {
        self.cursor.seek(from)?;
        let at = self.cursor.at();
        self.cursor.seek(to)?;
        self.cursor.cut(at)
    }

    fn native(&self, component: ComponentType) -> Option<ComponentType> {
        match self.hop {
            Hop::Down => Some(component),
            Hop::Up => self
                .remaps
                .data_component_type
                .get(u32::from(component.0))
                .and_then(|target| u16::try_from(target).ok())
                .map(ComponentType),
        }
    }

    fn tooltip(
        &mut self,
        walk: WireCheck<'_>,
        root: NodeId,
        input: &mut &'a [u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        let Some(Shape::Record { fields, .. }) = walk.node(root) else {
            return Err(self.fail(TranslateError::Internal));
        };
        let at = *input;
        match self.hop {
            Hop::Down => {
                let Some((split_lines, rest)) = fields.split_first() else {
                    return Err(self.fail(TranslateError::Internal));
                };
                walk.fields(
                    core::slice::from_ref(split_lines),
                    input,
                    level,
                    &mut CheckOnly,
                )?;
                if at.first() == Some(&0) {
                    self.degrade(1);
                }
                self.replace(at, input, &[])?;
                walk.fields(rest, input, level, self)
            }
            Hop::Up => {
                self.replace(at, at, &[1])?;
                walk.fields(fields, input, level, self)
            }
        }
    }

    fn sounds(
        &mut self,
        walk: WireCheck<'_>,
        root: NodeId,
        input: &mut &'a [u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        let Some(Shape::Record { fields, .. }) = walk.node(root) else {
            return Err(self.fail(TranslateError::Internal));
        };
        let inner = match self.hop {
            Hop::Down => level.saturating_add(1),
            Hop::Up => level,
        };
        for field in *fields {
            match self.sound_field(walk, field) {
                Some(sound) => self.sound(walk, sound, input, inner)?,
                None => walk.fields(core::slice::from_ref(field), input, level, self)?,
            }
        }
        Ok(())
    }

    fn sound_field(&self, walk: WireCheck<'_>, field: &Field) -> Option<NodeId> {
        let node = match self.hop {
            Hop::Down => match walk.node(field.shape) {
                Some(Shape::Optional(item)) => *item,
                _ => return None,
            },
            Hop::Up => field.shape,
        };
        match walk.node(node) {
            Some(Shape::EntryOrInline {
                registry: NameTable::SoundEvent,
                ..
            }) => Some(node),
            _ => None,
        }
    }

    fn sound(
        &mut self,
        walk: WireCheck<'_>,
        sound: NodeId,
        input: &mut &'a [u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        let Some(holder) = self.empty_sound.and_then(|empty| empty.checked_add(1)) else {
            return Err(self.fail(TranslateError::Unsupported));
        };
        let at = *input;
        match self.hop {
            Hop::Down => {
                let (present, rest) = at.split_first().ok_or(ShapeError::UnexpectedEnd)?;
                *input = rest;
                self.replace(at, rest, &[])?;
                if *present == 0 {
                    return self.put(holder);
                }
            }
            Hop::Up => {
                let mut rest = at;
                let raw = read_var_int(&mut rest).map_err(|_| ShapeError::Malformed)?;
                if u32::try_from(raw).ok() == Some(holder) {
                    *input = rest;
                    return self.replace(at, rest, &[0]);
                }
                self.replace(at, at, &[1])?;
            }
        }
        walk.value(sound, input, level, self)
    }
}

impl<'a> WireSink<'a> for Splice<'_, 'a, '_> {
    type Mark = Mark;

    fn entry(
        &mut self,
        table: NameTable,
        id: i32,
        form: IdForm,
        token: Token<'a>,
    ) -> Result<i32, ShapeError> {
        entry(self.cursor, self.remaps, table, id, form, token)
    }

    fn component(&mut self, raw: i32, token: Token<'a>) -> Result<Patch, ShapeError> {
        let Ok(source) = u32::try_from(raw) else {
            return Ok(Patch::Keep(raw));
        };
        let Some(target) = self.remaps.data_component_type.get(source) else {
            return match self.hop {
                Hop::Down => Ok(Patch::Drop(raw)),
                Hop::Up => Err(self.fail(TranslateError::MissingMapping {
                    domain: self.remaps.data_component_type.domain(),
                    id: source,
                })),
            };
        };
        if target != source {
            self.skip(token.at, token.rest)
                .map_err(|error| self.fail(error))?;
            self.put(target)?;
        }
        Ok(Patch::Keep(raw))
    }

    fn takes(&self, component: ComponentType) -> bool {
        matches!(
            self.native(component),
            Some(TOOLTIP_DISPLAY | CONSUMABLE | EQUIPPABLE)
        )
    }

    fn value(
        &mut self,
        walk: WireCheck<'_>,
        component: ComponentType,
        root: NodeId,
        input: &mut &'a [u8],
        level: u32,
    ) -> Result<(), ShapeError> {
        match self.native(component) {
            Some(TOOLTIP_DISPLAY) => self.tooltip(walk, root, input, level),
            Some(CONSUMABLE | EQUIPPABLE) => self.sounds(walk, root, input, level),
            _ => walk.value(root, input, level, self),
        }
    }

    fn hold(&mut self, count: Token<'a>) -> Result<Mark, ShapeError> {
        self.cursor
            .seek(count.at)
            .map_err(|error| self.fail(error))?;
        let mark = self.cursor.mark();
        self.cursor
            .seek(count.rest)
            .map_err(|error| self.fail(error))?;
        Ok(mark)
    }

    fn recount(&mut self, mark: Mark, count: u32) -> Result<(), ShapeError> {
        self.cursor
            .set_var_int(mark, count)
            .map_err(|error| self.fail(error))
    }

    fn cut(&mut self, from: &'a [u8], to: &'a [u8], _kind: Cut) -> Result<(), ShapeError> {
        self.degrade(1);
        self.replace(from, to, &[])
    }

    fn text(&mut self, token: Token<'a>) -> Result<(), ShapeError> {
        if self.hop == Hop::Up {
            return Ok(());
        }
        let removed = self
            .cursor
            .seek(token.at)
            .and_then(|()| HOVERS.text(self.cursor))
            .map_err(|error| self.fail(error))?;
        self.degrade(removed);
        Ok(())
    }
}

fn stack_var_int(input: &mut &[u8]) -> Result<i32, TranslateError> {
    read_var_int(input).map_err(|_| malformed())
}

const fn malformed() -> TranslateError {
    TranslateError::Malformed(Malformed::Stack)
}
