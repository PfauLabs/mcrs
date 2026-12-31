use crate::{ErrorKind, Result};

pub const MAX_NESTING: u32 = 64;

#[inline]
pub(crate) fn take<const N: usize>(r: &mut &[u8]) -> Result<[u8; N]> {
    let Some((bytes, rest)) = r.split_first_chunk::<N>() else {
        return Err(ErrorKind::UnexpectedEnd.into());
    };
    *r = rest;
    Ok(*bytes)
}
