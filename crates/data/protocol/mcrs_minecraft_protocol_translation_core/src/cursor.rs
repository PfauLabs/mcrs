use alloc::vec::Vec;

use mcrs_minecraft_item_shape::IdForm;
use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_item_shape::ShapeError;
use mcrs_minecraft_item_shape::Token;
use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::Encode;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol::nbt::WireString;
use mcrs_minecraft_protocol::nbt::split_wire;
use mcrs_minecraft_protocol::nbt::split_wire_strings;

use crate::remap::Remap;
use crate::remap::Remaps;
use crate::schema::Domain;
use crate::schema::Registry;
use crate::translate_error::MALFORMED;
use crate::translate_error::Malformed;
use crate::translate_error::TranslateError;

const INTENTIONALLY_EMPTY: &str = "minecraft:intentionally_empty";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct At(usize);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mark(usize);

pub struct Cursor<'a, 'o> {
    input: &'a [u8],
    pending: usize,
    read: usize,
    out: &'o mut Vec<u8>,
    failure: Option<TranslateError>,
}

impl<'a, 'o> Cursor<'a, 'o> {
    #[must_use]
    pub fn new(input: &'a [u8], out: &'o mut Vec<u8>) -> Self {
        Self {
            input,
            pending: 0,
            read: 0,
            out,
            failure: None,
        }
    }

    pub fn var_int(&mut self) -> Result<i32, TranslateError> {
        self.advance(read_var_int)
    }

    pub fn length(&mut self) -> Result<usize, TranslateError> {
        usize::try_from(self.var_int()?).map_err(|_| MALFORMED)
    }

    pub fn array<const N: usize>(&mut self) -> Result<[u8; N], TranslateError> {
        self.advance(read_array)
    }

    pub fn bytes(&mut self, len: usize) -> Result<&'a [u8], TranslateError> {
        self.advance(|input| take(input, len))
    }

    pub fn string(&mut self) -> Result<&'a [u8], TranslateError> {
        self.advance(|input| {
            let len = usize::try_from(read_var_int(input)?).map_err(|_| MALFORMED)?;
            take(input, len)
        })
    }

    pub fn nbt(&mut self) -> Result<&'a [u8], TranslateError> {
        self.advance(|input| split_wire(input).map_err(|_| MALFORMED))
    }

    pub fn nbt_strings(
        &mut self,
        visit: impl FnMut(WireString<'a>),
    ) -> Result<&'a [u8], TranslateError> {
        self.advance(|input| split_wire_strings(input, visit).map_err(|_| MALFORMED))
    }

    #[must_use]
    pub fn at(&self) -> At {
        At(self.read)
    }

    pub fn cut(&mut self, at: At) -> Result<(), TranslateError> {
        if at.0 > self.read {
            return Err(TranslateError::Internal);
        }
        let kept = self
            .input
            .get(self.pending..at.0)
            .ok_or(TranslateError::Internal)?;
        self.out.extend_from_slice(kept);
        self.pending = self.read;
        Ok(())
    }

    pub fn seek(&mut self, rest: &'a [u8]) -> Result<(), TranslateError> {
        if rest.len() > self.rest().len() {
            return Err(TranslateError::Internal);
        }
        self.read = self.input.len().saturating_sub(rest.len());
        Ok(())
    }

    pub fn put(&mut self, bytes: &[u8]) -> Result<(), TranslateError> {
        self.flush();
        self.out.extend_from_slice(bytes);
        Ok(())
    }

    pub fn put_encoded(&mut self, value: &impl Encode) -> Result<(), TranslateError> {
        self.flush();
        value
            .encode(&mut *self.out)
            .map_err(|_| TranslateError::Internal)
    }

    pub fn map_var_int(&mut self, remap: &Remap) -> Result<u32, TranslateError> {
        let at = self.at();
        let id = self.var_int()?;
        let source = u32::try_from(id).map_err(|_| MALFORMED)?;
        let target = remap.wire(source)?;
        if target != id {
            self.cut(at)?;
            self.put_encoded(&VarInt(target))?;
        }
        u32::try_from(target).map_err(|_| TranslateError::Internal)
    }

    pub fn holder_set(&mut self, remap: &Remap) -> Result<(), TranslateError> {
        match self.var_int()? {
            0 => self.string().map(drop),
            listed if listed < 0 => Err(MALFORMED),
            listed => (1..listed).try_for_each(|_| self.map_var_int(remap).map(drop)),
        }
    }

    pub fn trim_pattern_holder(&mut self) -> Result<(), TranslateError> {
        if self.var_int()? == 0 {
            self.string()?;
            self.nbt()?;
            self.bytes(1)?;
        }
        Ok(())
    }

    pub fn mark(&mut self) -> Mark {
        self.flush();
        Mark(self.out.len())
    }

    pub fn insert(&mut self, at: Mark, from: Mark) -> Result<(), TranslateError> {
        self.flush();
        if at.0 > from.0 {
            return Err(TranslateError::Internal);
        }
        let width = self
            .out
            .len()
            .checked_sub(from.0)
            .ok_or(TranslateError::Internal)?;
        move_tail(self.out, at.0, width, 0)
    }

    pub fn set_var_int(&mut self, at: Mark, value: u32) -> Result<(), TranslateError> {
        self.flush();
        let value = i32::try_from(value).map_err(|_| TranslateError::Internal)?;
        let mut old = self.out.get(at.0..).ok_or(TranslateError::Internal)?;
        let after = old.len();
        read_var_int(&mut old).map_err(|_| TranslateError::Internal)?;
        let stale = after.saturating_sub(old.len());
        let end = self.out.len();
        write_var_int(self.out, value)?;
        let same = match (
            at.0.checked_add(stale)
                .and_then(|old| self.out.get(at.0..old)),
            self.out.get(end..),
        ) {
            (Some(old), Some(new)) => old == new,
            _ => return Err(TranslateError::Internal),
        };
        if same {
            self.out.truncate(end);
            return Ok(());
        }
        let width = self.out.len().saturating_sub(end);
        move_tail(self.out, at.0, width, stale)
    }

    pub fn remove_marker(&mut self, count: Mark) -> Result<(), TranslateError> {
        self.flush();
        let mut after = self.out.get(count.0..).ok_or(TranslateError::Internal)?;
        let len = after.len();
        read_var_int(&mut after).map_err(|_| TranslateError::Internal)?;
        let marker = count
            .0
            .checked_add(len.saturating_sub(after.len()))
            .ok_or(TranslateError::Internal)?;
        if after.first() != Some(&0) {
            return Err(TranslateError::Internal);
        }
        move_tail(self.out, marker, 0, 1)
    }

    pub fn discard(&mut self, since: Mark) -> Result<(), TranslateError> {
        self.flush();
        if since.0 > self.out.len() {
            return Err(TranslateError::Internal);
        }
        self.out.truncate(since.0);
        Ok(())
    }

    pub fn written_since(&mut self, at: Mark) -> &[u8] {
        self.flush();
        self.out.get(at.0..).unwrap_or_default()
    }

    pub fn put_sound_holder(&mut self, remap: &Remap, id: u32) -> Result<(), TranslateError> {
        self.flush();
        sound_holder(remap, id, self.out)
    }

    #[must_use]
    pub fn rest(&self) -> &'a [u8] {
        self.input.get(self.read..).unwrap_or_default()
    }

    pub fn source<'b>(&mut self, input: &'b [u8]) -> Cursor<'b, '_> {
        self.flush();
        Cursor::new(input, self.out)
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

    pub(crate) fn untouched(&self, since: Mark) -> bool {
        self.pending == 0 && self.out.len() == since.0
    }

    pub(crate) fn finish(mut self) {
        self.read = self.input.len();
        self.flush();
    }

    fn advance<T>(
        &mut self,
        read: impl FnOnce(&mut &'a [u8]) -> Result<T, TranslateError>,
    ) -> Result<T, TranslateError> {
        let mut rest = self.rest();
        let value = read(&mut rest)?;
        self.read = self.input.len().saturating_sub(rest.len());
        Ok(value)
    }

    fn flush(&mut self) {
        if let Some(kept) = self.input.get(self.pending..self.read) {
            self.out.extend_from_slice(kept);
        }
        self.pending = self.read;
    }
}

pub fn read_var_int(input: &mut &[u8]) -> Result<i32, TranslateError> {
    VarInt::decode(input)
        .map(|value| value.0)
        .map_err(|_| TranslateError::Malformed(Malformed::Body))
}

fn write_var_int(out: &mut Vec<u8>, value: i32) -> Result<(), TranslateError> {
    VarInt(value)
        .encode(out)
        .map_err(|_| TranslateError::Internal)
}

pub fn read_array<const N: usize>(input: &mut &[u8]) -> Result<[u8; N], TranslateError> {
    let (head, rest) = input.split_first_chunk::<N>().ok_or(MALFORMED)?;
    *input = rest;
    Ok(*head)
}

pub fn take<'a>(input: &mut &'a [u8], len: usize) -> Result<&'a [u8], TranslateError> {
    let (head, rest) = input
        .split_at_checked(len)
        .ok_or(TranslateError::Malformed(Malformed::Body))?;
    *input = rest;
    Ok(head)
}

fn sound_holder(remap: &Remap, id: u32, out: &mut Vec<u8>) -> Result<(), TranslateError> {
    if let Some(target) = remap.get(id) {
        let holder = target
            .checked_add(1)
            .and_then(|holder| i32::try_from(holder).ok())
            .ok_or(TranslateError::Internal)?;
        return write_var_int(out, holder);
    }
    let key = if remap.from() > remap.to() {
        remap.to().source_only_sound(id)
    } else {
        older_only_sound(remap, id)
    };
    let key = key.ok_or(TranslateError::MissingMapping {
        domain: remap.domain(),
        id,
    })?;
    out.push(0);
    key.encode(&mut *out)
        .map_err(|_| TranslateError::Internal)?;
    out.push(u8::from(false));
    Ok(())
}

fn older_only_sound(remap: &Remap, id: u32) -> Option<&'static str> {
    let empty = remap.from().empty_sound();
    (empty == Some(id)).then_some(INTENTIONALLY_EMPTY)
}

fn move_tail(
    out: &mut Vec<u8>,
    at: usize,
    width: usize,
    stale: usize,
) -> Result<(), TranslateError> {
    let region = out.get_mut(at..).ok_or(TranslateError::Internal)?;
    region.reverse();
    let (moved, rest) = region
        .split_at_mut_checked(width)
        .ok_or(TranslateError::Internal)?;
    let kept = rest
        .len()
        .checked_sub(stale)
        .ok_or(TranslateError::Internal)?;
    let (middle, _) = rest
        .split_at_mut_checked(kept)
        .ok_or(TranslateError::Internal)?;
    moved.reverse();
    middle.reverse();
    let len = out
        .len()
        .checked_sub(stale)
        .ok_or(TranslateError::Internal)?;
    out.truncate(len);
    Ok(())
}

pub fn entry<'a>(
    cursor: &mut Cursor<'a, '_>,
    remaps: &Remaps,
    table: NameTable,
    id: i32,
    form: IdForm,
    token: Token<'a>,
) -> Result<i32, ShapeError> {
    let Some(remap) = table_remap(remaps, table).map_err(|error| cursor.stash(error))? else {
        return Ok(id);
    };
    let source = u32::try_from(id).map_err(|_| cursor.stash(stack_malformed()))?;
    let replaced = if table == NameTable::SoundEvent && form == IdForm::Holder {
        replace(cursor, token, |cursor| {
            cursor.put_sound_holder(&remap, source)
        })
    } else {
        let target = remap.map(source).map_err(|error| cursor.stash(error))?;
        if target == source {
            return Ok(id);
        }
        let wire = wire_id(form, target)
            .and_then(|wire| i32::try_from(wire).ok())
            .ok_or_else(|| cursor.stash(TranslateError::Internal))?;
        replace(cursor, token, |cursor| cursor.put_encoded(&VarInt(wire)))
    };
    replaced.map_err(|error| cursor.stash(error))?;
    Ok(id)
}

fn replace<'a, 'o>(
    cursor: &mut Cursor<'a, 'o>,
    token: Token<'a>,
    write: impl FnOnce(&mut Cursor<'a, 'o>) -> Result<(), TranslateError>,
) -> Result<(), TranslateError> {
    cursor.seek(token.at)?;
    let at = cursor.at();
    cursor.seek(token.rest)?;
    cursor.cut(at)?;
    write(cursor)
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
