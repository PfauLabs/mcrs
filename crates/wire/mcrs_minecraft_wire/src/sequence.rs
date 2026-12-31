use std::ops::{Deref, DerefMut};

use crate::input::{check_limit, take, take_array};
use crate::{Decode, DecodeWithin, Encode, EncodeWithin, Result, Sink, decode_count, encode_count};

const MAX_RESERVE: usize = 1 << 20;

impl<T: Encode> EncodeWithin for [T] {
    #[inline]
    fn encode_within(&self, max: usize, out: &mut impl Sink) -> Result<()> {
        encode_count(self.len(), max, out)?;
        T::encode_items(self, out)
    }
}

impl<T: Encode> Encode for [T] {
    #[inline]
    fn encode(&self, out: &mut impl Sink) -> Result<()> {
        self.encode_within(usize::MAX, out)
    }
}

impl<T: Encode> EncodeWithin for Vec<T> {
    #[inline]
    fn encode_within(&self, max: usize, out: &mut impl Sink) -> Result<()> {
        self.as_slice().encode_within(max, out)
    }
}

impl<T: Encode> Encode for Vec<T> {
    #[inline]
    fn encode(&self, out: &mut impl Sink) -> Result<()> {
        self.as_slice().encode(out)
    }
}

impl<'a, T: Decode<'a>> DecodeWithin<'a> for Vec<T> {
    fn decode_within(max: usize, input: &mut &'a [u8]) -> Result<Self> {
        let len = decode_count(input, max)?;
        let mut items = Vec::with_capacity(len.min(MAX_RESERVE / size_of::<T>().max(1)));
        for _ in 0..len {
            items.push(T::decode(input)?);
        }
        Ok(items)
    }
}

impl<'a, T: Decode<'a>> Decode<'a> for Vec<T> {
    #[inline]
    fn decode(input: &mut &'a [u8]) -> Result<Self> {
        Self::decode_within(usize::MAX, input)
    }
}

impl<'a, T: Decode<'a>> DecodeWithin<'a> for Box<[T]> {
    fn decode_within(max: usize, input: &mut &'a [u8]) -> Result<Self> {
        Vec::decode_within(max, input).map(Vec::into_boxed_slice)
    }
}

impl<'a, T: Decode<'a>> Decode<'a> for Box<[T]> {
    #[inline]
    fn decode(input: &mut &'a [u8]) -> Result<Self> {
        Self::decode_within(usize::MAX, input)
    }
}

impl<'a> DecodeWithin<'a> for &'a [u8] {
    #[inline]
    fn decode_within(max: usize, input: &mut &'a [u8]) -> Result<Self> {
        let len = decode_count(input, max)?;
        take(input, len)
    }
}

impl<'a> Decode<'a> for &'a [u8] {
    #[inline]
    fn decode(input: &mut &'a [u8]) -> Result<Self> {
        Self::decode_within(usize::MAX, input)
    }
}

impl<T: Encode, const N: usize> Encode for [T; N] {
    #[inline]
    fn encode(&self, out: &mut impl Sink) -> Result<()> {
        T::encode_items(self, out)
    }
}

impl<'a, T: Decode<'a> + Default, const N: usize> Decode<'a> for [T; N] {
    #[inline]
    fn decode(input: &mut &'a [u8]) -> Result<Self> {
        let mut values = core::array::from_fn(|_| T::default());
        for value in &mut values {
            *value = T::decode(input)?;
        }
        Ok(values)
    }
}

impl<'a, const N: usize> Decode<'a> for &'a [u8; N] {
    #[inline]
    fn decode(input: &mut &'a [u8]) -> Result<Self> {
        take_array(input)
    }
}

macro_rules! tuples {
    ($(($($name:ident: $ty:ident),+))+) => {$(
        impl<$($ty: Encode),+> Encode for ($($ty,)+) {
            #[inline]
            fn encode(&self, out: &mut impl Sink) -> Result<()> {
                let ($($name,)+) = self;
                $($name.encode(out)?;)+
                Ok(())
            }
        }

        impl<'a, $($ty: Decode<'a>),+> Decode<'a> for ($($ty,)+) {
            #[inline]
            fn decode(input: &mut &'a [u8]) -> Result<Self> {
                Ok(($($ty::decode(input)?,)+))
            }
        }
    )+};
}

tuples! {
    (a: A, b: B)
    (a: A, b: B, c: C)
    (a: A, b: B, c: C, d: D)
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Default, Debug)]
pub struct RawBytes<'a>(pub &'a [u8]);

impl EncodeWithin for RawBytes<'_> {
    #[inline]
    fn encode_within(&self, max: usize, out: &mut impl Sink) -> Result<()> {
        check_limit(self.0.len(), max)?;
        out.put(self.0);
        Ok(())
    }
}

impl Encode for RawBytes<'_> {
    #[inline]
    fn encode(&self, out: &mut impl Sink) -> Result<()> {
        self.encode_within(usize::MAX, out)
    }
}

impl<'a> DecodeWithin<'a> for RawBytes<'a> {
    #[inline]
    fn decode_within(max: usize, input: &mut &'a [u8]) -> Result<Self> {
        check_limit(input.len(), max)?;
        Ok(RawBytes(std::mem::take(input)))
    }
}

impl<'a> Decode<'a> for RawBytes<'a> {
    #[inline]
    fn decode(input: &mut &'a [u8]) -> Result<Self> {
        Self::decode_within(usize::MAX, input)
    }
}

impl<'a> Deref for RawBytes<'a> {
    type Target = &'a [u8];

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for RawBytes<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl<'a> From<&'a [u8]> for RawBytes<'a> {
    fn from(bytes: &'a [u8]) -> Self {
        RawBytes(bytes)
    }
}

impl<'a> From<RawBytes<'a>> for &'a [u8] {
    fn from(raw: RawBytes<'a>) -> Self {
        raw.0
    }
}
