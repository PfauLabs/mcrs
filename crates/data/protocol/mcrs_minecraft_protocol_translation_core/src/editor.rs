use alloc::vec::Vec;
use core::cmp::Reverse;
use core::ptr;

use mcrs_minecraft_item_shape::IdForm;
use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_item_shape::ShapeError;
use mcrs_minecraft_item_shape::Token;
use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::Encode;
use mcrs_minecraft_protocol::VarInt;

use crate::cursor::stack_malformed;
use crate::cursor::table_remap;
use crate::cursor::wire_id;
use crate::remap::Remap;
use crate::remap::Remaps;
use crate::sound_holder::sound_holder;
use crate::translate_error::MALFORMED;
use crate::translate_error::TranslateError;

#[derive(Clone, Debug, Default)]
pub struct Edits {
    list: Vec<Edit>,
    bytes: Vec<u8>,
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
    failure: Option<TranslateError>,
}

impl<'a, 'e> Editor<'a, 'e> {
    #[must_use]
    pub fn new(input: &'a [u8], edits: &'e mut Edits) -> Self {
        edits.list.clear();
        edits.bytes.clear();
        Self {
            input,
            read: 0,
            edits,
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
        let Edits { list, bytes } = self.edits;
        for index in 0..list.len() {
            let scope = list.get(index).ok_or(TranslateError::Internal)?.scope;
            let inner = list
                .get_mut(scope.from..scope.to)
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
        let mut copied = 0;
        let mut cover: Option<(usize, usize)> = None;
        for edit in list.iter().filter(|edit| !edit.absorbed) {
            if cover.is_some_and(|(start, end)| inside(edit, start, end)) {
                continue;
            }
            if edit.start < copied {
                return Err(TranslateError::Internal);
            }
            let kept = self
                .input
                .get(copied..edit.start)
                .ok_or(TranslateError::Internal)?;
            out.extend_from_slice(kept);
            let written = bytes
                .get(edit.from..edit.to)
                .ok_or(TranslateError::Internal)?;
            out.extend_from_slice(written);
            copied = edit.end;
            if edit.start != edit.end {
                cover = Some((edit.start, edit.end));
            }
        }
        let rest = self.input.get(copied..).ok_or(TranslateError::Internal)?;
        out.extend_from_slice(rest);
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

fn inside(edit: &Edit, start: usize, end: usize) -> bool {
    if edit.start == edit.end {
        start < edit.start && edit.start < end
    } else {
        start <= edit.start && edit.end <= end && (edit.start, edit.end) != (start, end)
    }
}

pub fn edit_entry<'a>(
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
