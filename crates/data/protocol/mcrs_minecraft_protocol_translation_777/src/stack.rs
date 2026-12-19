use alloc::vec::Vec;
use mcrs_minecraft_protocol::Decode;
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

use mcrs_minecraft_protocol_translation_core::Editor;
use mcrs_minecraft_protocol_translation_core::MAX_HASHED_ENTRIES;
use mcrs_minecraft_protocol_translation_core::Malformed;
use mcrs_minecraft_protocol_translation_core::Part;
use mcrs_minecraft_protocol_translation_core::Remap;
use mcrs_minecraft_protocol_translation_core::Remaps;
use mcrs_minecraft_protocol_translation_core::TranslateError;
use mcrs_minecraft_protocol_translation_core::edit_entry;

use crate::configuration::HOVERS;

const STACK_COMPONENTS_LEVEL: u32 = 2;
const HASH_BYTES: usize = 4;
const TOOLTIP_DISPLAY: ComponentType =
    ComponentType(registry::data_component_type::TOOLTIP_DISPLAY);
const CONSUMABLE: ComponentType = ComponentType(registry::data_component_type::CONSUMABLE);
const EQUIPPABLE: ComponentType = ComponentType(registry::data_component_type::EQUIPPABLE);

pub(crate) fn stack_down(
    remaps: &Remaps,
    e: &mut Editor<'_, '_>,
    degraded: &mut u64,
) -> Result<(), TranslateError> {
    let mut probe = e.rest();
    scan_wire(&SHAPES, &mut probe, &mut |_, _| {}, &mut |_| {}).map_err(TranslateError::from)?;
    translate(Hop::Down, Layout::Stack, remaps, e, degraded)
}

pub(crate) fn template_down(
    remaps: &Remaps,
    e: &mut Editor<'_, '_>,
    degraded: &mut u64,
) -> Result<(), TranslateError> {
    translate(Hop::Down, Layout::Template, remaps, e, degraded)
}

pub(crate) fn cost_down(
    remaps: &Remaps,
    e: &mut Editor<'_, '_>,
    degraded: &mut u64,
) -> Result<(), TranslateError> {
    let id = stack_part(e)?;
    let source = u32::try_from(id.value().0).map_err(|_| malformed())?;
    let mapped = remaps.item.wire(source)?;
    if mapped != id.value().0 {
        e.replace(&id, &VarInt(mapped))?;
    }
    stack_part(e)?;
    let listed = e.span(|e| {
        let listed = stack_part(e)?.value().0;
        for _ in 0..u32::try_from(listed).map_err(|_| malformed())? {
            let raw = stack_part(e)?.value().0;
            let component = u16::try_from(raw)
                .map(ComponentType)
                .map_err(|_| malformed())?;
            let mut rest = e.rest();
            SHAPES
                .check(
                    component,
                    &mut rest,
                    STACK_COMPONENTS_LEVEL.saturating_add(1),
                )
                .map_err(TranslateError::from)?;
            e.read_to(rest)?;
        }
        Ok(listed)
    })?;
    let mut entries = listed.bytes();
    let count = VarInt::decode(&mut entries).map_err(|_| TranslateError::Internal)?;
    let mut patch = Vec::with_capacity(entries.len().saturating_add(6));
    count
        .encode(&mut patch)
        .map_err(|_| TranslateError::Internal)?;
    let prefix = patch.len();
    patch.push(0);
    patch.extend_from_slice(entries);
    let input = patch.as_slice();
    e.replace_source(&listed, input, |source| {
        let mut rest = input;
        let mut splice = Splice::new(Hop::Down, remaps, source, degraded);
        let walked = SHAPES.patch(&mut rest, STACK_COMPONENTS_LEVEL, &mut splice);
        splice.finish(walked, rest)?;
        let marker = input
            .get(prefix..)
            .zip(input.get(prefix.saturating_add(1)..))
            .ok_or(TranslateError::Internal)?;
        let marker = source.between(marker.0, marker.1)?;
        source.remove(&marker)
    })
}

pub(crate) fn stack_up(remaps: &Remaps, e: &mut Editor<'_, '_>) -> Result<(), TranslateError> {
    let stack = e.span(|e| translate(Hop::Up, Layout::Stack, remaps, e, &mut 0))?;
    e.check(&stack, whole_stack)
}

fn whole_stack(bytes: &[u8]) -> Result<(), TranslateError> {
    let mut rest = bytes;
    scan_wire(&SHAPES, &mut rest, &mut |_, _| {}, &mut |_| {}).map_err(TranslateError::from)?;
    if rest.is_empty() {
        Ok(())
    } else {
        Err(malformed())
    }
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
    e: &mut Editor<'_, '_>,
    degraded: &mut u64,
) -> Result<(), TranslateError> {
    let mut rest = e.rest();
    let input = &mut rest;
    let count = match layout {
        Layout::Stack => stack_var_int(input)?,
        Layout::Template => 1,
    };
    let mut splice = Splice::new(hop, remaps, e, degraded);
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

pub(crate) fn hashed_stack_up(
    remaps: &Remaps,
    e: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    map_id(&remaps.item, e)?;
    stack_part(e)?;
    for entries in [Entries::Hashed, Entries::Bare] {
        let size = stack_part(e)?.value().0;
        if !(0..=MAX_HASHED_ENTRIES).contains(&size) {
            return Err(malformed());
        }
        for _ in 0..size {
            map_id(&remaps.data_component_type, e)?;
            if entries == Entries::Hashed {
                e.bytes(HASH_BYTES).map_err(|_| malformed())?;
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

fn map_id(remap: &Remap, e: &mut Editor<'_, '_>) -> Result<(), TranslateError> {
    let id = stack_part(e)?;
    let source = u32::try_from(id.value().0).map_err(|_| malformed())?;
    let target = remap.wire(source)?;
    if target != id.value().0 {
        e.replace(&id, &VarInt(target))?;
    }
    Ok(())
}

struct Splice<'c, 'a, 'e> {
    editor: &'c mut Editor<'a, 'e>,
    remaps: &'c Remaps,
    hop: Hop,
    empty_sound: Option<u32>,
    degraded: &'c mut u64,
}

impl<'c, 'a, 'e> Splice<'c, 'a, 'e> {
    fn new(
        hop: Hop,
        remaps: &'c Remaps,
        editor: &'c mut Editor<'a, 'e>,
        degraded: &'c mut u64,
    ) -> Self {
        let older = match hop {
            Hop::Down => remaps.sound_event.to(),
            Hop::Up => remaps.sound_event.from(),
        };
        Self {
            editor,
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
        self.editor.settle(walked)?;
        self.editor.read_to(rest).map(drop)
    }

    fn fail(&mut self, error: TranslateError) -> ShapeError {
        self.editor.stash(error)
    }

    fn field(&mut self, at: &'a [u8], rest: &'a [u8]) -> Result<Part<'a, ()>, ShapeError> {
        self.editor
            .between(at, rest)
            .map_err(|error| self.fail(error))
    }

    fn replace(
        &mut self,
        at: &'a [u8],
        rest: &'a [u8],
        value: &impl Encode,
    ) -> Result<(), ShapeError> {
        let field = self.field(at, rest)?;
        let replaced = self.editor.replace(&field, value);
        replaced.map_err(|error| self.fail(error))
    }

    fn remove(&mut self, at: &'a [u8], rest: &'a [u8]) -> Result<(), ShapeError> {
        let field = self.field(at, rest)?;
        let removed = self.editor.remove(&field);
        removed.map_err(|error| self.fail(error))
    }

    fn insert(&mut self, at: &'a [u8], value: &impl Encode) -> Result<(), ShapeError> {
        let field = self.field(at, at)?;
        let inserted = self.editor.insert(&field, value);
        inserted.map_err(|error| self.fail(error))
    }

    fn var_int(&mut self, value: u32) -> Result<VarInt, ShapeError> {
        i32::try_from(value)
            .map(VarInt)
            .map_err(|_| self.fail(TranslateError::Internal))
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
                self.remove(at, input)?;
                walk.fields(rest, input, level, self)
            }
            Hop::Up => {
                self.insert(at, &1u8)?;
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
                if *present == 0 {
                    let holder = self.var_int(holder)?;
                    return self.replace(at, rest, &holder);
                }
                self.remove(at, rest)?;
            }
            Hop::Up => {
                let mut rest = at;
                let raw = VarInt::decode(&mut rest).map_err(|_| ShapeError::Malformed)?;
                if u32::try_from(raw.0).ok() == Some(holder) {
                    *input = rest;
                    return self.replace(at, rest, &0u8);
                }
                self.insert(at, &1u8)?;
            }
        }
        walk.value(sound, input, level, self)
    }
}

impl<'a> WireSink<'a> for Splice<'_, 'a, '_> {
    type Mark = Part<'a, ()>;

    fn entry(
        &mut self,
        table: NameTable,
        id: i32,
        form: IdForm,
        token: Token<'a>,
    ) -> Result<i32, ShapeError> {
        edit_entry(self.editor, self.remaps, table, id, form, token)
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
            let target = self.var_int(target)?;
            self.replace(token.at, token.rest, &target)?;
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

    fn hold(&mut self, count: Token<'a>) -> Result<Part<'a, ()>, ShapeError> {
        self.field(count.at, count.rest)
    }

    fn recount(&mut self, mark: Part<'a, ()>, count: u32) -> Result<(), ShapeError> {
        self.editor
            .recount(&mark, count)
            .map_err(|error| self.fail(error))
    }

    fn cut(&mut self, from: &'a [u8], to: &'a [u8], _kind: Cut) -> Result<(), ShapeError> {
        self.degrade(1);
        self.remove(from, to)
    }

    fn text(&mut self, token: Token<'a>) -> Result<(), ShapeError> {
        if self.hop == Hop::Up {
            return Ok(());
        }
        let field = self.field(token.at, token.rest)?;
        let removed = HOVERS
            .edit_text(self.editor, &field)
            .map_err(|error| self.fail(error))?;
        self.degrade(removed);
        Ok(())
    }
}

fn stack_var_int(input: &mut &[u8]) -> Result<i32, TranslateError> {
    VarInt::decode(input)
        .map(|value| value.0)
        .map_err(|_| malformed())
}

fn stack_part<'a>(e: &mut Editor<'a, '_>) -> Result<Part<'a, VarInt>, TranslateError> {
    e.read::<VarInt>().map_err(|_| malformed())
}

const fn malformed() -> TranslateError {
    TranslateError::Malformed(Malformed::Stack)
}
