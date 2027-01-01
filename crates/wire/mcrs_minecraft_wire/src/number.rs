use alloc::vec::Vec;

use crate::input::{take, take_array};
use crate::{Decode, Encode, Result, Sink};

macro_rules! numbers {
    ($($ty:ty $({ $($encode:item)* } { $($decode:item)* })?),+ $(,)?) => {$(
        impl Encode for $ty {
            #[inline]
            fn encode(&self, out: &mut impl Sink) -> Result<()> {
                out.put(&self.to_be_bytes());
                Ok(())
            }

            $($($encode)*)?
        }

        impl Decode<'_> for $ty {
            #[inline]
            fn decode(input: &mut &[u8]) -> Result<Self> {
                take_array(input).map(|bytes| Self::from_be_bytes(*bytes))
            }

            $($($decode)*)?
        }
    )+};
}

numbers!(
    u8 {
        #[inline]
        fn encode_items(items: &[u8], out: &mut impl Sink) -> Result<()> {
            out.put(items);
            Ok(())
        }
    } {
        #[inline]
        fn decode_items(len: usize, input: &mut &[u8]) -> Result<Vec<u8>> {
            take(input, len).map(<[u8]>::to_vec)
        }

        #[inline]
        fn decode_array<const N: usize>(input: &mut &[u8]) -> Result<[u8; N]> {
            take_array(input).copied()
        }
    },
    i8 {
        #[inline]
        fn encode_items(items: &[i8], out: &mut impl Sink) -> Result<()> {
            out.put(bytemuck::cast_slice(items));
            Ok(())
        }
    } {
        #[inline]
        fn decode_array<const N: usize>(input: &mut &[u8]) -> Result<[i8; N]> {
            take_array::<N>(input).map(|bytes| bytes.map(u8::cast_signed))
        }
    },
);

macro_rules! wide_numbers {
    ($($ty:ty),+ $(,)?) => {$(
        numbers!($ty {} {
            #[inline]
            fn decode_array<const N: usize>(input: &mut &[u8]) -> Result<[$ty; N]> {
                let bytes = take(input, N.saturating_mul(size_of::<$ty>()))?;
                let (chunks, _) = bytes.as_chunks();
                let mut values = [<$ty>::default(); N];
                for (value, chunk) in values.iter_mut().zip(chunks) {
                    *value = <$ty>::from_be_bytes(*chunk);
                }
                Ok(values)
            }
        });
    )+};
}

wide_numbers!(u16, u32, u64, u128, i16, i32, i64, i128, f32, f64);

impl Encode for bool {
    #[inline]
    fn encode(&self, out: &mut impl Sink) -> Result<()> {
        u8::from(*self).encode(out)
    }

    #[inline]
    fn encode_items(items: &[bool], out: &mut impl Sink) -> Result<()> {
        out.put(bytemuck::cast_slice(items));
        Ok(())
    }
}

impl Decode<'_> for bool {
    #[inline]
    fn decode(input: &mut &[u8]) -> Result<Self> {
        u8::decode(input).map(|byte| byte != 0)
    }
}

#[cfg(feature = "uuid")]
impl Encode for uuid::Uuid {
    #[inline]
    fn encode(&self, out: &mut impl Sink) -> Result<()> {
        self.as_u128().encode(out)
    }
}

#[cfg(feature = "uuid")]
impl Decode<'_> for uuid::Uuid {
    #[inline]
    fn decode(input: &mut &[u8]) -> Result<Self> {
        u128::decode(input).map(Self::from_u128)
    }
}
