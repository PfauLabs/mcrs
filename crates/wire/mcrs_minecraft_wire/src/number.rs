use crate::input::take_array;
use crate::{Decode, Encode, Result, Sink};

macro_rules! numbers {
    ($($ty:ty $({ $($extra:item)+ })?),+ $(,)?) => {$(
        impl Encode for $ty {
            #[inline]
            fn encode(&self, out: &mut impl Sink) -> Result<()> {
                out.put(&self.to_be_bytes());
                Ok(())
            }

            $($($extra)+)?
        }

        impl Decode<'_> for $ty {
            #[inline]
            fn decode(input: &mut &[u8]) -> Result<Self> {
                take_array(input).map(|bytes| Self::from_be_bytes(*bytes))
            }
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
    },
    u16,
    u32,
    u64,
    u128,
    i8,
    i16,
    i32,
    i64,
    i128,
    f32,
    f64,
);

impl Encode for bool {
    #[inline]
    fn encode(&self, out: &mut impl Sink) -> Result<()> {
        u8::from(*self).encode(out)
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
