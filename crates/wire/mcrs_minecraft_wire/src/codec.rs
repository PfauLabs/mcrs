use crate::error::Site;
use crate::{ErrorKind, Result, Sink};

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
    T::decode(input).map_err(|error| site.mark(error))
}

#[inline]
pub fn write<T: Encode + ?Sized>(
    value: &T,
    out: &mut impl Sink,
    site: &'static Site,
) -> Result<()> {
    value.encode(out).map_err(|error| site.mark(error))
}
