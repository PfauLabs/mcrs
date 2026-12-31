use alloc::vec::Vec;

use arrayvec::ArrayVec;

use crate::{ErrorKind, Result, Sink, Site};

const MAX_RESERVE: usize = 1 << 20;

pub trait Encode {
    fn encode(&self, out: &mut impl Sink) -> Result<()>;

    #[inline]
    fn encode_items(items: &[Self], out: &mut impl Sink) -> Result<()>
    where
        Self: Sized,
    {
        for item in items {
            item.encode(out)?;
        }
        Ok(())
    }
}

pub trait Decode<'a>: Sized {
    fn decode(input: &mut &'a [u8]) -> Result<Self>;

    #[inline]
    fn decode_items(len: usize, input: &mut &'a [u8]) -> Result<Vec<Self>> {
        decode_each(len, input)
    }

    #[inline]
    fn decode_array<const N: usize>(input: &mut &'a [u8]) -> Result<[Self; N]> {
        collect_array(input)
    }
}

fn decode_each<'a, T: Decode<'a>>(len: usize, input: &mut &'a [u8]) -> Result<Vec<T>> {
    let mut items = Vec::with_capacity(len.min(MAX_RESERVE / size_of::<T>().max(1)));
    for _ in 0..len {
        items.push(T::decode(input)?);
    }
    Ok(items)
}

fn collect_array<'a, T: Decode<'a>, const N: usize>(input: &mut &'a [u8]) -> Result<[T; N]> {
    let mut values = ArrayVec::<T, N>::new();
    while !values.is_full() {
        values.push(T::decode(input)?);
    }
    values
        .into_inner()
        .map_err(|_| ErrorKind::UnexpectedEnd.into())
}

pub fn decode_whole<'a, T: Decode<'a>>(body: &'a [u8]) -> Result<T> {
    let mut input = body;
    let value = T::decode(&mut input)?;
    if input.is_empty() {
        Ok(value)
    } else {
        Err(ErrorKind::TrailingBytes(input.len()).into())
    }
}

#[inline]
pub fn read<'a, T: Decode<'a>>(input: &mut &'a [u8], site: &'static Site) -> Result<T> {
    T::decode(input).map_err(|error| error.at(site))
}

#[inline]
pub fn write<T: Encode + ?Sized>(
    value: &T,
    out: &mut impl Sink,
    site: &'static Site,
) -> Result<()> {
    value.encode(out).map_err(|error| error.at(site))
}
