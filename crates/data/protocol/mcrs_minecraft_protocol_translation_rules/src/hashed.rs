use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::VarInt;

use mcrs_minecraft_protocol_translation_core::Editor;
use mcrs_minecraft_protocol_translation_core::Remaps;
use mcrs_minecraft_protocol_translation_core::{MALFORMED, Malformed, TranslateError};

const ABSENT: u8 = 0;
const PRESENT: u8 = 1;
const HASH_LEN: usize = 4;

pub const MAX_HASHED_ENTRIES: i32 = 256;

pub fn hashed_extent<'a>(input: &mut &'a [u8]) -> Result<&'a [u8], TranslateError> {
    let start = *input;
    VarInt::decode(input).map_err(|_| MALFORMED)?;
    VarInt::decode(input).map_err(|_| MALFORMED)?;
    for _ in 0..entry_count(input)? {
        VarInt::decode(input).map_err(|_| MALFORMED)?;
        *input = input.get(HASH_LEN..).ok_or(MALFORMED)?;
    }
    for _ in 0..entry_count(input)? {
        VarInt::decode(input).map_err(|_| MALFORMED)?;
    }
    start
        .get(..start.len().saturating_sub(input.len()))
        .ok_or(TranslateError::Internal)
}

pub fn entry_count(input: &mut &[u8]) -> Result<i32, TranslateError> {
    bounded(VarInt::decode(input).map_err(|_| MALFORMED)?.0)
}

fn bounded(count: i32) -> Result<i32, TranslateError> {
    match count {
        0..=MAX_HASHED_ENTRIES => Ok(count),
        _ => Err(TranslateError::Malformed(Malformed::Body)),
    }
}

pub fn map_claim_with(
    e: &mut Editor<'_, '_>,
    remaps: &Remaps,
    component: impl Fn(u32) -> Result<i32, TranslateError>,
) -> Result<(), TranslateError> {
    match *e.read::<u8>()?.value() {
        ABSENT => return Ok(()),
        PRESENT => {}
        _ => return Err(MALFORMED),
    }
    e.map_var_int(&remaps.item)?;
    e.read::<VarInt>()?;
    for _ in 0..bounded(e.read::<VarInt>()?.value().0)? {
        map_component(e, &component)?;
        e.bytes(HASH_LEN)?;
    }
    for _ in 0..bounded(e.read::<VarInt>()?.value().0)? {
        map_component(e, &component)?;
    }
    Ok(())
}

fn map_component(
    e: &mut Editor<'_, '_>,
    component: &impl Fn(u32) -> Result<i32, TranslateError>,
) -> Result<(), TranslateError> {
    let id = e.read::<VarInt>()?;
    let source = u32::try_from(id.value().0).map_err(|_| MALFORMED)?;
    let target = component(source)?;
    if target != id.value().0 {
        e.replace(&id, &VarInt(target))?;
    }
    Ok(())
}
