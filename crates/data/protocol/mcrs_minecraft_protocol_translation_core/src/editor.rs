use alloc::vec::Vec;
use core::cmp::Reverse;
use core::ptr;

use mcrs_minecraft_item_shape::IdForm;
use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_item_shape::ShapeError;
use mcrs_minecraft_item_shape::ShapeTable;
use mcrs_minecraft_item_shape::Token;
use mcrs_minecraft_item_stack_wire::scan_wire;
use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::Encode;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol::nbt::WireNbt;

use crate::remap::Remap;
use crate::remap::Remaps;
use crate::schema::Domain;
use crate::schema::Registry;
use crate::sound_holder::sound_holder;
use crate::translate_error::MALFORMED;
use crate::translate_error::Malformed;
use crate::translate_error::TranslateError;

#[derive(Clone, Debug, Default)]
pub struct Edits {
    list: Vec<Edit>,
    bytes: Vec<u8>,
    checks: Vec<Check>,
}

impl Edits {
    pub fn apply<'a, R>(
        &mut self,
        input: &'a [u8],
        out: &mut Vec<u8>,
        rule: impl FnOnce(&mut Editor<'a, '_>) -> Result<R, TranslateError>,
    ) -> Result<R, TranslateError> {
        let mut editor = Editor::new(input, self);
        let value = rule(&mut editor)?;
        editor.finish(out)?;
        Ok(value)
    }
}

#[derive(Clone, Copy, Debug)]
struct Check {
    start: usize,
    end: usize,
    shapes: &'static ShapeTable<'static>,
}

#[derive(Clone, Copy)]
enum Piece<'i> {
    Input(&'i [u8]),
    Written { from: usize, to: usize },
}

#[derive(Clone, Copy, Debug)]
struct Edit {
    start: usize,
    end: usize,
    from: usize,
    to: usize,
    added: usize,
    scope: Scope,
    absorbed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Scope {
    from: usize,
    to: usize,
}

impl Scope {
    const fn empty(at: usize) -> Self {
        Self { from: at, to: at }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part<'a, T> {
    value: T,
    bytes: &'a [u8],
    start: usize,
    scope: Scope,
}

impl<'a, T> Part<'a, T> {
    #[must_use]
    pub fn value(&self) -> &T {
        &self.value
    }

    #[must_use]
    pub fn bytes(&self) -> &'a [u8] {
        self.bytes
    }

    fn end(&self) -> Result<usize, TranslateError> {
        self.start
            .checked_add(self.bytes.len())
            .ok_or(TranslateError::Internal)
    }
}

pub struct Editor<'a, 'e> {
    input: &'a [u8],
    read: usize,
    edits: &'e mut Edits,
    base: usize,
    checks: usize,
    failure: Option<TranslateError>,
}

#[derive(Clone, Copy, Debug)]
pub struct Collapsed<'a, 'r> {
    field: Part<'a, ()>,
    output: &'r [u8],
}

impl<'a, 'r> Collapsed<'a, 'r> {
    #[must_use]
    pub fn field(&self) -> Part<'a, ()> {
        self.field
    }

    #[must_use]
    pub fn output(&self) -> &'r [u8] {
        self.output
    }
}

impl<'a, 'e> Editor<'a, 'e> {
    #[must_use]
    pub fn new(input: &'a [u8], edits: &'e mut Edits) -> Self {
        edits.list.clear();
        edits.bytes.clear();
        edits.checks.clear();
        Self {
            input,
            read: 0,
            edits,
            base: 0,
            checks: 0,
            failure: None,
        }
    }

    pub fn read<T: Decode<'a> + Copy>(&mut self) -> Result<Part<'a, T>, TranslateError> {
        let mut rest = self.rest();
        let value = T::decode(&mut rest).map_err(|_| MALFORMED)?;
        let start = self.read;
        self.read = self.offset(rest)?;
        self.part(value, start, self.read)
    }

    pub fn length(&mut self) -> Result<Part<'a, usize>, TranslateError> {
        let read = self.read::<VarInt>()?;
        let value = usize::try_from(read.value.0).map_err(|_| MALFORMED)?;
        Ok(Part {
            value,
            bytes: read.bytes,
            start: read.start,
            scope: read.scope,
        })
    }

    pub fn bytes(&mut self, len: usize) -> Result<Part<'a, &'a [u8]>, TranslateError> {
        let (head, rest) = self.rest().split_at_checked(len).ok_or(MALFORMED)?;
        let start = self.read;
        self.read = self.offset(rest)?;
        self.part(head, start, self.read)
    }

    #[must_use]
    pub fn here(&self) -> Part<'a, ()> {
        Part {
            value: (),
            bytes: self.input.get(self.read..self.read).unwrap_or_default(),
            start: self.read,
            scope: Scope::empty(self.edits.list.len()),
        }
    }

    pub fn read_to(&mut self, rest: &'a [u8]) -> Result<Part<'a, ()>, TranslateError> {
        let end = self.offset(rest)?;
        if end < self.read {
            return Err(TranslateError::Internal);
        }
        let start = self.read;
        self.read = end;
        self.part((), start, end)
    }

    pub fn between(&self, at: &'a [u8], rest: &'a [u8]) -> Result<Part<'a, ()>, TranslateError> {
        let (start, end) = (self.offset(at)?, self.offset(rest)?);
        if start > end {
            return Err(TranslateError::Internal);
        }
        self.part((), start, end)
    }

    pub fn span<R>(
        &mut self,
        rule: impl FnOnce(&mut Self) -> Result<R, TranslateError>,
    ) -> Result<Part<'a, R>, TranslateError> {
        let (start, from) = (self.read, self.edits.list.len());
        let value = rule(self)?;
        let mut part = self.part(value, start, self.read)?;
        part.scope = Scope {
            from,
            to: self.edits.list.len(),
        };
        Ok(part)
    }

    pub fn replace<T>(
        &mut self,
        field: &Part<'a, T>,
        value: &impl Encode,
    ) -> Result<(), TranslateError> {
        let end = self.owned(field)?;
        let from = self.encode(value)?;
        self.push(field.start, end, from, field.scope);
        Ok(())
    }

    pub fn replace_changed<T>(
        &mut self,
        field: &Part<'a, T>,
        value: &impl Encode,
    ) -> Result<(), TranslateError> {
        let end = self.owned(field)?;
        let from = self.encode(value)?;
        if self.edits.bytes.get(from..) == Some(field.bytes) {
            self.edits.bytes.truncate(from);
            return Ok(());
        }
        self.push(field.start, end, from, field.scope);
        Ok(())
    }

    pub fn remove<T>(&mut self, field: &Part<'a, T>) -> Result<(), TranslateError> {
        let end = self.owned(field)?;
        let from = self.edits.bytes.len();
        self.push(field.start, end, from, field.scope);
        Ok(())
    }

    pub fn insert<T>(
        &mut self,
        after: &Part<'a, T>,
        value: &impl Encode,
    ) -> Result<(), TranslateError> {
        let end = self.owned(after)?;
        let from = self.encode(value)?;
        let scope = Scope::empty(self.edits.list.len());
        self.push(end, end, from, scope);
        Ok(())
    }

    pub fn map_var_int(&mut self, remap: &Remap) -> Result<u32, TranslateError> {
        let id = self.read::<VarInt>()?;
        let source = u32::try_from(id.value.0).map_err(|_| MALFORMED)?;
        let target = remap.wire(source)?;
        if target != id.value.0 {
            self.replace(&id, &VarInt(target))?;
        }
        u32::try_from(target).map_err(|_| TranslateError::Internal)
    }

    pub fn map_optional_block_state(&mut self, states: &Remap) -> Result<(), TranslateError> {
        let source = self.read::<VarInt>()?;
        let state = u32::try_from(source.value.0).map_err(|_| MALFORMED)?;
        let mapped = if state == 0 { 0 } else { states.wire(state)? };
        if mapped != source.value.0 {
            self.replace(&source, &VarInt(mapped))?;
        }
        Ok(())
    }

    pub fn holder_set(&mut self, remap: &Remap) -> Result<(), TranslateError> {
        match self.read::<VarInt>()?.value.0 {
            0 => self.read::<&[u8]>().map(drop),
            listed if listed < 0 => Err(MALFORMED),
            listed => (1..listed).try_for_each(|_| self.map_var_int(remap).map(drop)),
        }
    }

    pub fn trim_pattern_holder(&mut self) -> Result<(), TranslateError> {
        if self.read::<VarInt>()?.value.0 == 0 {
            self.read::<&[u8]>()?;
            self.read::<WireNbt>()?;
            self.bytes(1)?;
        }
        Ok(())
    }

    pub fn recount<T>(&mut self, count: &Part<'a, T>, value: u32) -> Result<(), TranslateError> {
        let mut old = count.bytes;
        let unchanged = VarInt::decode(&mut old)
            .ok()
            .and_then(|old| u32::try_from(old.0).ok())
            == Some(value);
        if unchanged {
            return Ok(());
        }
        let value = i32::try_from(value).map_err(|_| TranslateError::Internal)?;
        self.replace(count, &VarInt(value))
    }

    pub fn check_stack<T>(
        &mut self,
        field: &Part<'a, T>,
        shapes: &'static ShapeTable<'static>,
    ) -> Result<(), TranslateError> {
        let end = self.owned(field)?;
        self.edits.checks.push(Check {
            start: field.start,
            end,
            shapes,
        });
        Ok(())
    }

    pub fn replace_source<'b, T, R>(
        &mut self,
        field: &Part<'a, T>,
        input: &'b [u8],
        rule: impl FnOnce(&mut Editor<'b, '_>) -> Result<R, TranslateError>,
    ) -> Result<R, TranslateError> {
        let end = self.owned(field)?;
        let base = self.edits.list.len();
        let checks = self.edits.checks.len();
        let mut source = Editor {
            input,
            read: 0,
            edits: &mut *self.edits,
            base,
            checks,
            failure: None,
        };
        let value = rule(&mut source)?;
        let Edits {
            list,
            bytes,
            checks: added,
        } = &mut *self.edits;
        if added.len() != checks {
            return Err(TranslateError::Internal);
        }
        let from = bytes.len();
        let inner = list.get_mut(base..).ok_or(TranslateError::Internal)?;
        apply(input, 0, inner, base, |piece| write_piece(bytes, piece))?;
        list.truncate(base);
        self.push(field.start, end, from, field.scope);
        Ok(value)
    }

    pub fn collapse<T>(
        &mut self,
        field: &Part<'a, T>,
    ) -> Result<Collapsed<'a, '_>, TranslateError> {
        let end = self.owned(field)?;
        let start = field.start;
        let Edits {
            list,
            bytes,
            checks,
        } = &mut *self.edits;
        let own = list.get(self.base..).ok_or(TranslateError::Internal)?;
        let kept = own
            .iter()
            .rposition(|edit| edit.start < start || edit.end > end)
            .map_or(0, |last| last.saturating_add(1));
        let run = self.base.saturating_add(kept);
        let earlier = own.get(..kept).ok_or(TranslateError::Internal)?;
        let checked = checks.get(self.checks..).ok_or(TranslateError::Internal)?;
        if earlier.iter().any(|edit| overlaps(edit, start, end))
            || checked
                .iter()
                .any(|check| check.start < end && start < check.end)
        {
            return Err(TranslateError::Internal);
        }
        if run == list.len() {
            let scope = Scope::empty(run);
            return Ok(Collapsed {
                field: Part {
                    value: (),
                    bytes: field.bytes,
                    start,
                    scope,
                },
                output: field.bytes,
            });
        }
        let from = bytes.len();
        let input = self.input.get(..end).ok_or(TranslateError::Internal)?;
        let inner = list.get_mut(run..).ok_or(TranslateError::Internal)?;
        apply(input, start, inner, run, |piece| write_piece(bytes, piece))?;
        list.truncate(run);
        self.push(start, end, from, Scope::empty(run));
        let output = self
            .edits
            .bytes
            .get(from..)
            .ok_or(TranslateError::Internal)?;
        Ok(Collapsed {
            field: Part {
                value: (),
                bytes: field.bytes,
                start,
                scope: Scope {
                    from: run,
                    to: run.saturating_add(1),
                },
            },
            output,
        })
    }

    #[must_use]
    pub fn changed(&self) -> bool {
        !self.edits.list.is_empty()
    }

    #[must_use]
    pub fn rest(&self) -> &'a [u8] {
        self.input.get(self.read..).unwrap_or_default()
    }

    pub fn stash(&mut self, error: TranslateError) -> ShapeError {
        self.failure.get_or_insert(error);
        ShapeError::Malformed
    }

    pub fn settle(&mut self, walked: Result<(), ShapeError>) -> Result<(), TranslateError> {
        walked.map_err(|error| {
            self.failure
                .take()
                .unwrap_or_else(|| TranslateError::from(error))
        })
    }

    pub(crate) fn finish(self, out: &mut Vec<u8>) -> Result<(), TranslateError> {
        let Edits {
            list,
            bytes,
            checks,
        } = self.edits;
        let start = out.len();
        apply(self.input, 0, list, 0, |piece| {
            let written = match piece {
                Piece::Input(kept) => kept,
                Piece::Written { from, to } => {
                    bytes.get(from..to).ok_or(TranslateError::Internal)?
                }
            };
            out.extend_from_slice(written);
            Ok(())
        })?;
        for check in checks.iter() {
            let from = output_offset(list, check.start)?;
            let to = output_offset(list, check.end)?;
            let range = start
                .checked_add(from)
                .zip(start.checked_add(to))
                .ok_or(TranslateError::Internal)?;
            let written = out.get(range.0..range.1).ok_or(TranslateError::Internal)?;
            let mut rest = written;
            scan_wire(check.shapes, &mut rest, &mut |_, _| {}, &mut |_| {})
                .map_err(TranslateError::from)?;
            if !rest.is_empty() {
                return Err(TranslateError::Malformed(Malformed::Stack));
            }
        }
        Ok(())
    }

    fn part<T>(&self, value: T, start: usize, end: usize) -> Result<Part<'a, T>, TranslateError> {
        Ok(Part {
            value,
            bytes: self.input.get(start..end).ok_or(TranslateError::Internal)?,
            start,
            scope: Scope::empty(self.edits.list.len()),
        })
    }

    fn offset(&self, suffix: &'a [u8]) -> Result<usize, TranslateError> {
        let start = self
            .input
            .len()
            .checked_sub(suffix.len())
            .ok_or(TranslateError::Internal)?;
        let tail = self.input.get(start..).ok_or(TranslateError::Internal)?;
        if suffix.is_empty() || ptr::eq(tail.as_ptr(), suffix.as_ptr()) {
            Ok(start)
        } else {
            Err(TranslateError::Internal)
        }
    }

    fn owned<T>(&self, field: &Part<'a, T>) -> Result<usize, TranslateError> {
        let end = field.end()?;
        let same = self
            .input
            .get(field.start..end)
            .is_some_and(|bytes| ptr::eq(bytes.as_ptr(), field.bytes.as_ptr()));
        let scoped = field.scope.from <= field.scope.to && field.scope.to <= self.edits.list.len();
        if same && scoped {
            Ok(end)
        } else {
            Err(TranslateError::Internal)
        }
    }

    fn encode(&mut self, value: &impl Encode) -> Result<usize, TranslateError> {
        let from = self.edits.bytes.len();
        value
            .encode(&mut self.edits.bytes)
            .map_err(|_| TranslateError::Internal)?;
        Ok(from)
    }

    fn push(&mut self, start: usize, end: usize, from: usize, scope: Scope) {
        let added = self.edits.list.len();
        self.edits.list.push(Edit {
            start,
            end,
            from,
            to: self.edits.bytes.len(),
            added,
            scope,
            absorbed: false,
        });
    }
}

fn write_piece(bytes: &mut Vec<u8>, piece: Piece<'_>) -> Result<(), TranslateError> {
    match piece {
        Piece::Input(kept) => {
            bytes.extend_from_slice(kept);
            Ok(())
        }
        Piece::Written { from, to } => {
            if from > to || to > bytes.len() {
                return Err(TranslateError::Internal);
            }
            bytes.extend_from_within(from..to);
            Ok(())
        }
    }
}

fn apply<'i>(
    input: &'i [u8],
    start: usize,
    list: &mut [Edit],
    base: usize,
    mut emit: impl FnMut(Piece<'i>) -> Result<(), TranslateError>,
) -> Result<(), TranslateError> {
    for index in 0..list.len() {
        let scope = list.get(index).ok_or(TranslateError::Internal)?.scope;
        let from = scope.from.checked_sub(base);
        let to = scope.to.checked_sub(base);
        let inner = from
            .zip(to)
            .and_then(|(from, to)| list.get_mut(from..to))
            .ok_or(TranslateError::Internal)?;
        for edit in inner {
            edit.absorbed = true;
        }
    }
    list.sort_unstable_by_key(|edit| {
        (
            edit.start,
            edit.start != edit.end,
            Reverse(edit.end),
            edit.added,
        )
    });
    let mut copied = start;
    let mut cover: Option<(usize, usize)> = None;
    for edit in list.iter_mut().filter(|edit| !edit.absorbed) {
        if cover.is_some_and(|(start, end)| inside(edit, start, end)) {
            edit.absorbed = true;
            continue;
        }
        if edit.start < copied {
            return Err(TranslateError::Internal);
        }
        let kept = input
            .get(copied..edit.start)
            .ok_or(TranslateError::Internal)?;
        emit(Piece::Input(kept))?;
        emit(Piece::Written {
            from: edit.from,
            to: edit.to,
        })?;
        copied = edit.end;
        if edit.start != edit.end {
            cover = Some((edit.start, edit.end));
        }
    }
    let rest = input.get(copied..).ok_or(TranslateError::Internal)?;
    emit(Piece::Input(rest))
}

fn output_offset(list: &[Edit], at: usize) -> Result<usize, TranslateError> {
    let (mut added, mut removed) = (0usize, 0usize);
    for edit in list.iter().filter(|edit| !edit.absorbed && edit.start < at) {
        if at < edit.end {
            return Err(TranslateError::Internal);
        }
        let written = edit
            .to
            .checked_sub(edit.from)
            .ok_or(TranslateError::Internal)?;
        let cut = edit
            .end
            .checked_sub(edit.start)
            .ok_or(TranslateError::Internal)?;
        added = added.checked_add(written).ok_or(TranslateError::Internal)?;
        removed = removed.checked_add(cut).ok_or(TranslateError::Internal)?;
    }
    at.checked_add(added)
        .and_then(|offset| offset.checked_sub(removed))
        .ok_or(TranslateError::Internal)
}

fn overlaps(edit: &Edit, start: usize, end: usize) -> bool {
    if edit.start == edit.end {
        start < edit.start && edit.start < end
    } else {
        edit.start < end && start < edit.end
    }
}

fn inside(edit: &Edit, start: usize, end: usize) -> bool {
    if edit.start == edit.end {
        start < edit.start && edit.start < end
    } else {
        start <= edit.start && edit.end <= end && (edit.start, edit.end) != (start, end)
    }
}

pub fn entry<'a>(
    editor: &mut Editor<'a, '_>,
    remaps: &Remaps,
    table: NameTable,
    id: i32,
    form: IdForm,
    token: Token<'a>,
) -> Result<i32, ShapeError> {
    let Some(remap) = table_remap(remaps, table).map_err(|error| editor.stash(error))? else {
        return Ok(id);
    };
    let source = u32::try_from(id).map_err(|_| editor.stash(stack_malformed()))?;
    let field = editor
        .between(token.at, token.rest)
        .map_err(|error| editor.stash(error))?;
    let replaced = if table == NameTable::SoundEvent && form == IdForm::Holder {
        sound_holder(&remap, source).and_then(|holder| editor.replace(&field, &holder))
    } else {
        let target = remap.map(source).map_err(|error| editor.stash(error))?;
        if target == source {
            return Ok(id);
        }
        let wire = wire_id(form, target)
            .and_then(|wire| i32::try_from(wire).ok())
            .ok_or_else(|| editor.stash(TranslateError::Internal))?;
        editor.replace(&field, &VarInt(wire))
    };
    replaced.map_err(|error| editor.stash(error))?;
    Ok(id)
}

fn table_remap(remaps: &Remaps, table: NameTable) -> Result<Option<Remap>, TranslateError> {
    let known = match table {
        NameTable::Item => Some(remaps.item),
        NameTable::Block => Some(remaps.block),
        NameTable::EntityType => Some(remaps.entity_type),
        NameTable::DataComponentType => Some(remaps.data_component_type),
        NameTable::SoundEvent => Some(remaps.sound_event),
        NameTable::MobEffect => Some(remaps.mob_effect),
        NameTable::Potion => Some(remaps.potion),
        _ => None,
    };
    if known.is_some() {
        return Ok(known);
    }
    let Some(registry) = Registry::all().find(|registry| table.registry() == registry.name())
    else {
        return Ok(None);
    };
    let (from, to) = (remaps.item.from(), remaps.item.to());
    let domain = Domain::Registry(registry);
    match (from.domain_len(domain), to.domain_len(domain)) {
        (None, None) => Ok(None),
        (Some(_), Some(_)) => Remap::new(from, to, domain)
            .map(Some)
            .map_err(|_| TranslateError::Unsupported),
        _ => Err(TranslateError::Unsupported),
    }
}

fn wire_id(form: IdForm, target: u32) -> Option<u32> {
    match form {
        IdForm::Plain => Some(target),
        IdForm::Holder => target.checked_add(1),
    }
}

const fn stack_malformed() -> TranslateError {
    TranslateError::Malformed(Malformed::Stack)
}
