use crate::{ErrorKind, Result};

pub(crate) fn take<const N: usize>(r: &mut &[u8]) -> Result<[u8; N]> {
    let (bytes, rest) = r.split_first_chunk::<N>().ok_or(ErrorKind::UnexpectedEnd)?;
    *r = rest;
    Ok(*bytes)
}
