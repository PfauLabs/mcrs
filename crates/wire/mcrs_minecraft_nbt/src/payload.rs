use crate::kind::Kind;

#[inline]
pub(crate) const fn fixed_size(kind: Kind) -> Option<usize> {
    match kind {
        Kind::Byte => Some(1),
        Kind::Short => Some(2),
        Kind::Int | Kind::Float => Some(4),
        Kind::Long | Kind::Double => Some(8),
        _ => None,
    }
}

#[inline]
pub(crate) fn take_array<const N: usize>(input: &mut &[u8]) -> Option<[u8; N]> {
    let (&head, tail) = input.split_first_chunk()?;
    *input = tail;
    Some(head)
}

#[inline]
pub(crate) fn take_string<'a>(input: &mut &'a [u8]) -> Option<&'a [u8]> {
    let length = u16::from_be_bytes(take_array(input)?);
    input.split_off(..usize::from(length))
}

#[inline]
pub(crate) fn list_head(input: &mut &[u8]) -> Option<(u8, i32)> {
    let [element] = take_array(input)?;
    Some((element, i32::from_be_bytes(take_array(input)?)))
}

pub(crate) enum Extent {
    Indexed,
    Bytes(usize),
}

#[inline]
pub(crate) fn extent(kind: Kind, payload: &[u8]) -> Option<Extent> {
    let mut head = payload;
    let elements = |head: &mut &[u8], size: usize| {
        let length = usize::try_from(i32::from_be_bytes(take_array(head)?)).ok()?;
        length.checked_mul(size)?.checked_add(4)
    };
    let bytes = match kind {
        Kind::Byte => 1,
        Kind::Short => 2,
        Kind::Int | Kind::Float => 4,
        Kind::Long | Kind::Double => 8,
        Kind::String => 2 + usize::from(u16::from_be_bytes(take_array(&mut head)?)),
        Kind::ByteArray => elements(&mut head, 1)?,
        Kind::IntArray => elements(&mut head, 4)?,
        Kind::LongArray => elements(&mut head, 8)?,
        Kind::List => {
            let (element, length) = list_head(&mut head)?;
            let size = match Kind::from_id(element).and_then(fixed_size) {
                Some(size) => size,
                None if length == 0 => 0,
                None => return Some(Extent::Indexed),
            };
            usize::try_from(length)
                .ok()?
                .checked_mul(size)?
                .checked_add(5)?
        }
        Kind::Compound => return Some(Extent::Indexed),
    };
    Some(Extent::Bytes(bytes))
}
