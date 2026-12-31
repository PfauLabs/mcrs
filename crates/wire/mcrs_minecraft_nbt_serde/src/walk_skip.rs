use mcrs_minecraft_nbt::{
    BYTE_ARRAY_ID, BYTE_ID, COMPOUND_ID, DOUBLE_ID, END_ID, INT_ARRAY_ID, LIST_ID, LONG_ARRAY_ID,
    MAX_DEPTH, ReadError, STRING_ID,
};

use crate::walk_reader::width;

#[derive(Default)]
pub(crate) struct Skipped {
    pub(crate) bytes: u64,
    pub(crate) tags: u64,
}

type Rest<'a> = Result<&'a [u8], ReadError>;

#[inline(always)]
fn take(input: &[u8], length: usize) -> Rest<'_> {
    input.get(length..).ok_or(ReadError::UnexpectedEnd)
}

#[inline(always)]
fn count(input: &[u8]) -> Result<(usize, &[u8]), ReadError> {
    let (&head, rest) = input.split_first_chunk().ok_or(ReadError::UnexpectedEnd)?;
    let length = i32::from_be_bytes(head);
    match usize::try_from(length) {
        Ok(length) => Ok((length, rest)),
        Err(_) => Err(ReadError::NegativeLength(length)),
    }
}

#[inline(always)]
fn string<'a>(input: &'a [u8], seen: &mut Skipped) -> Rest<'a> {
    let (&head, rest) = input.split_first_chunk().ok_or(ReadError::UnexpectedEnd)?;
    let length = usize::from(u16::from_be_bytes(head));
    seen.bytes += 2 * length as u64;
    take(rest, length)
}

#[inline(always)]
pub(crate) fn value<'a>(input: &'a [u8], id: u8, level: u32, seen: &mut Skipped) -> Rest<'a> {
    let element = match id {
        BYTE_ID..=DOUBLE_ID => {
            seen.bytes += width(id) as u64;
            return take(input, width(id));
        }
        STRING_ID => return string(input, seen),
        COMPOUND_ID => return compound(input, level, seen),
        LIST_ID => return list(input, level, seen),
        BYTE_ARRAY_ID => 1,
        INT_ARRAY_ID => 4,
        LONG_ARRAY_ID => 8,
        _ => return Err(ReadError::UnknownKind(id)),
    };
    let (count, input) = count(input)?;
    let length = count.checked_mul(element).ok_or(ReadError::UnexpectedEnd)?;
    seen.bytes += length as u64;
    take(input, length)
}

#[inline(never)]
fn compound<'a>(mut input: &'a [u8], level: u32, seen: &mut Skipped) -> Rest<'a> {
    if level >= MAX_DEPTH {
        return Err(ReadError::TooDeep);
    }
    loop {
        let (&id, rest) = input.split_first().ok_or(ReadError::UnexpectedEnd)?;
        seen.bytes += 1;
        if id == END_ID {
            return Ok(rest);
        }
        seen.tags += 1;
        let rest = string(rest, seen)?;
        input = value(rest, id, level + 1, seen)?;
    }
}

#[inline(never)]
fn list<'a>(input: &'a [u8], level: u32, seen: &mut Skipped) -> Rest<'a> {
    if level >= MAX_DEPTH {
        return Err(ReadError::TooDeep);
    }
    let (&element, input) = input.split_first().ok_or(ReadError::UnexpectedEnd)?;
    let (length, mut input) = count(input)?;
    seen.bytes += 5 + 4 * length as u64;
    seen.tags += length as u64;
    if length == 0 {
        return Ok(input);
    }
    match element {
        END_ID => Err(ReadError::EndList(
            i32::try_from(length).unwrap_or(i32::MAX),
        )),
        BYTE_ID..=DOUBLE_ID => {
            let total = length
                .checked_mul(width(element))
                .ok_or(ReadError::UnexpectedEnd)?;
            seen.bytes += total as u64;
            take(input, total)
        }
        BYTE_ARRAY_ID..=LONG_ARRAY_ID => {
            if length > input.len() {
                return Err(ReadError::UnexpectedEnd);
            }
            for _ in 0..length {
                input = value(input, element, level + 1, seen)?;
            }
            Ok(input)
        }
        _ => Err(ReadError::UnknownKind(element)),
    }
}
