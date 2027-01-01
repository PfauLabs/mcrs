use alloc::borrow::Cow;
use alloc::borrow::ToOwned;
use alloc::boxed::Box;

use crate::{Decode, Encode, Result, Sink};

impl<T: Encode> Encode for Option<T> {
    #[inline]
    fn encode(&self, out: &mut impl Sink) -> Result<()> {
        match self {
            Some(value) => {
                true.encode(out)?;
                value.encode(out)
            }
            None => false.encode(out),
        }
    }
}

impl<'a, T: Decode<'a>> Decode<'a> for Option<T> {
    #[inline]
    fn decode(input: &mut &'a [u8]) -> Result<Self> {
        bool::decode(input)?.then(|| T::decode(input)).transpose()
    }
}

impl<T: Encode + ?Sized> Encode for &T {
    #[inline]
    fn encode(&self, out: &mut impl Sink) -> Result<()> {
        (**self).encode(out)
    }
}

impl<T: Encode + ?Sized> Encode for Box<T> {
    #[inline]
    fn encode(&self, out: &mut impl Sink) -> Result<()> {
        (**self).encode(out)
    }
}

impl<'a, T: Decode<'a>> Decode<'a> for Box<T> {
    #[inline]
    fn decode(input: &mut &'a [u8]) -> Result<Self> {
        T::decode(input).map(Box::new)
    }
}

impl<T: Encode + ToOwned + ?Sized> Encode for Cow<'_, T> {
    #[inline]
    fn encode(&self, out: &mut impl Sink) -> Result<()> {
        (**self).encode(out)
    }
}

impl<'a, T> Decode<'a> for Cow<'_, T>
where
    T: ToOwned + ?Sized,
    T::Owned: Decode<'a>,
{
    #[inline]
    fn decode(input: &mut &'a [u8]) -> Result<Self> {
        T::Owned::decode(input).map(Cow::Owned)
    }
}
