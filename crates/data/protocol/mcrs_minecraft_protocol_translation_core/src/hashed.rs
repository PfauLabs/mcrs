use mcrs_minecraft_protocol::VarInt;

use crate::cursor::{Cursor, read_var_int, take};
use crate::remap::Remaps;
use crate::translate_error::{MALFORMED, Malformed, TranslateError};

const ABSENT: u8 = 0;
const PRESENT: u8 = 1;
const HASH_LEN: usize = 4;

pub const MAX_HASHED_ENTRIES: i32 = 256;

pub fn hashed_extent<'a>(input: &mut &'a [u8]) -> Result<&'a [u8], TranslateError> {
    let start = *input;
    read_var_int(input)?;
    read_var_int(input)?;
    for _ in 0..entry_count(input)? {
        read_var_int(input)?;
        take(input, 4)?;
    }
    for _ in 0..entry_count(input)? {
        read_var_int(input)?;
    }
    start
        .get(..start.len().saturating_sub(input.len()))
        .ok_or(TranslateError::Internal)
}

pub fn entry_count(input: &mut &[u8]) -> Result<i32, TranslateError> {
    bounded(read_var_int(input)?)
}

fn bounded(count: i32) -> Result<i32, TranslateError> {
    match count {
        0..=MAX_HASHED_ENTRIES => Ok(count),
        _ => Err(TranslateError::Malformed(Malformed::Body)),
    }
}

pub fn map_claim(c: &mut Cursor<'_, '_>, remaps: &Remaps) -> Result<(), TranslateError> {
    map_claim_with(c, remaps, |id| remaps.data_component_type.wire(id))
}

pub fn map_claim_with(
    c: &mut Cursor<'_, '_>,
    remaps: &Remaps,
    component: impl Fn(u32) -> Result<i32, TranslateError>,
) -> Result<(), TranslateError> {
    match c.array()? {
        [ABSENT] => return Ok(()),
        [PRESENT] => {}
        _ => return Err(MALFORMED),
    }
    c.map_var_int(&remaps.item)?;
    c.var_int()?;
    for _ in 0..bounded(c.var_int()?)? {
        map_component(c, &component)?;
        c.bytes(HASH_LEN)?;
    }
    for _ in 0..bounded(c.var_int()?)? {
        map_component(c, &component)?;
    }
    Ok(())
}

fn map_component(
    c: &mut Cursor<'_, '_>,
    component: &impl Fn(u32) -> Result<i32, TranslateError>,
) -> Result<(), TranslateError> {
    let at = c.at();
    let id = c.var_int()?;
    let source = u32::try_from(id).map_err(|_| MALFORMED)?;
    let target = component(source)?;
    if target != id {
        c.cut(at)?;
        c.put_encoded(&VarInt(target))?;
    }
    Ok(())
}
