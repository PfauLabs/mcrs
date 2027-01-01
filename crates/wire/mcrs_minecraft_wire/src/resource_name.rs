use core::fmt;
use core::marker::PhantomData;

use derive_where::derive_where;
use mcrs_minecraft_resource::{ResourceKey, ResourceKeyBuf, ResourceLocation, ResourceLocationBuf};
use mcrs_minecraft_resource_id::Id;

use crate::input::{MAX_TEXT_UNITS, decode_text, encode_count, encode_text};
use crate::{
    Decode, Encode, Error, ErrorKind, Result, Sink, decode_registry_id, encode_registry_id,
};

impl<'a> Decode<'a> for ResourceLocation<'a> {
    fn decode(input: &mut &'a [u8]) -> Result<Self> {
        ResourceLocation::parse(decode_text(input, MAX_TEXT_UNITS)?)
            .ok_or_else(|| Error::invalid("not a valid resource location"))
    }
}

impl Encode for ResourceLocation<'_> {
    fn encode(&self, out: &mut impl Sink) -> Result<()> {
        encode_count(self.len(), MAX_TEXT_UNITS, out)?;
        out.put(self.namespace().as_bytes());
        out.put(b":");
        out.put(self.path().as_bytes());
        Ok(())
    }
}

impl Encode for ResourceLocationBuf {
    fn encode(&self, out: &mut impl Sink) -> Result<()> {
        encode_text(self.as_str(), MAX_TEXT_UNITS, out)
    }
}

impl Decode<'_> for ResourceLocationBuf {
    fn decode(input: &mut &[u8]) -> Result<Self> {
        ResourceLocation::decode(input).map(ResourceLocation::to_buf)
    }
}

impl<T> Encode for ResourceKey<'_, T> {
    fn encode(&self, out: &mut impl Sink) -> Result<()> {
        self.location().encode(out)
    }
}

impl<T> Encode for ResourceKeyBuf<T> {
    fn encode(&self, out: &mut impl Sink) -> Result<()> {
        self.location().encode(out)
    }
}

impl<T> Decode<'_> for ResourceKeyBuf<T> {
    fn decode(input: &mut &[u8]) -> Result<Self> {
        ResourceLocationBuf::decode(input).map(Self::from_location)
    }
}

impl<R> Encode for Id<R> {
    #[inline]
    fn encode(&self, out: &mut impl Sink) -> Result<()> {
        encode_registry_id(self.number(), out)
    }
}

impl<R> Decode<'_> for Id<R> {
    #[inline]
    fn decode(input: &mut &[u8]) -> Result<Self> {
        let number = decode_registry_id(input)?;
        Id::checked(number, usize::from(u16::MAX) + 1).ok_or_else(|| {
            ErrorKind::OutOfRange {
                what: "registry id",
                value: i32::from(number),
            }
            .into()
        })
    }
}

#[derive_where(Clone, Copy, PartialEq, Eq, Hash)]
pub struct WireId<R> {
    number: u16,
    registry: PhantomData<fn() -> R>,
}

impl<R> WireId<R> {
    pub const fn new(number: u16) -> Self {
        WireId {
            number,
            registry: PhantomData,
        }
    }

    pub const fn number(self) -> u16 {
        self.number
    }
}

impl<R> From<Id<R>> for WireId<R> {
    fn from(id: Id<R>) -> Self {
        WireId::new(id.number())
    }
}

impl<R> fmt::Debug for WireId<R> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{}", self.number)
    }
}

impl<R> Encode for WireId<R> {
    fn encode(&self, out: &mut impl Sink) -> Result<()> {
        encode_registry_id(self.number, out)
    }
}

impl<R> Decode<'_> for WireId<R> {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        decode_registry_id(r).map(WireId::new)
    }
}
