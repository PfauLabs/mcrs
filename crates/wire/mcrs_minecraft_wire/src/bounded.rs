use std::borrow::Cow;
use std::fmt::Display;
use std::io::Write;
use std::ops::Deref;

#[cfg(feature = "resource")]
use mcrs_minecraft_resource_id::{Namer, Resolve, ResolveError, Resolver};

use crate::check_len::check_len;
use crate::codec::{cautious_capacity, decode_len, decode_str, encode_len, encode_str};
use crate::raw::RawBytes;
use crate::{Decode, Encode, Result};
#[cfg(feature = "resource")]
use crate::{FromWire, WireNames};

#[derive(Copy, Clone, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(transparent))]
pub struct Bounded<T, const MAX: usize>(pub T);

impl<T, const MAX: usize> Bounded<T, MAX> {
    pub fn map_into<U: From<T>>(self) -> Bounded<U, MAX> {
        Bounded(self.0.into())
    }
}

impl<T, const MAX: usize> Deref for Bounded<T, MAX> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.0
    }
}

impl<T, const MAX: usize> From<T> for Bounded<T, MAX> {
    fn from(value: T) -> Self {
        Bounded(value)
    }
}

impl<T: Display, const MAX: usize> Display for Bounded<T, MAX> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

#[cfg(feature = "resource")]
impl<T: Resolve, const MAX: usize> Resolve for Bounded<T, MAX> {
    type Named = Bounded<T::Named, MAX>;

    fn resolve<C: Resolver>(named: Self::Named, ctx: &C) -> Result<Self, ResolveError> {
        T::resolve(named.0, ctx).map(Bounded)
    }

    fn name<C: Namer>(&self, names: &C) -> Result<Self::Named, ResolveError> {
        self.0.name(names).map(Bounded)
    }
}

#[cfg(feature = "resource")]
impl<T: FromWire, const MAX: usize> FromWire for Bounded<T, MAX> {
    type Wire = Bounded<T::Wire, MAX>;

    fn from_wire<C: WireNames>(wire: Self::Wire, ctx: &C) -> Result<Self, ResolveError> {
        T::from_wire(wire.0, ctx).map(Bounded)
    }

    fn to_wire<C: WireNames>(&self, ctx: &C) -> Result<Self::Wire, ResolveError> {
        self.0.to_wire(ctx).map(Bounded)
    }
}

fn encode_bounded_slice<T: Encode>(items: &[T], max_len: usize, mut w: impl Write) -> Result<()> {
    check_len(items.len(), max_len)?;
    encode_len(items.len(), &mut w)?;
    T::encode_slice(items, w)
}

pub(crate) fn decode_bounded_vec<'a, T: Decode<'a>>(
    r: &mut &'a [u8],
    max_len: usize,
) -> Result<Vec<T>> {
    let len = decode_len(r)?;
    check_len(len, max_len)?;

    let mut vec = Vec::with_capacity(cautious_capacity::<T>(len, r));

    for _ in 0..len {
        vec.push(T::decode(r)?);
    }

    Ok(vec)
}

impl<T: Encode, const MAX_LEN: usize> Encode for Bounded<&'_ [T], MAX_LEN> {
    fn encode(&self, w: impl Write) -> Result<()> {
        encode_bounded_slice(self.0, MAX_LEN, w)
    }
}

impl<'a, const MAX_LEN: usize> Decode<'a> for Bounded<&'a [u8], MAX_LEN> {
    fn decode(r: &mut &'a [u8]) -> Result<Self> {
        let res = <&[u8]>::decode(r)?;
        check_len(res.len(), MAX_LEN)?;
        Ok(Bounded(res))
    }
}

impl<T: Encode, const MAX_LEN: usize> Encode for Bounded<Vec<T>, MAX_LEN> {
    fn encode(&self, w: impl Write) -> Result<()> {
        encode_bounded_slice(self.0.as_slice(), MAX_LEN, w)
    }
}

impl<'a, T: Decode<'a>, const MAX_LEN: usize> Decode<'a> for Bounded<Vec<T>, MAX_LEN> {
    fn decode(r: &mut &'a [u8]) -> Result<Self> {
        Ok(Bounded(decode_bounded_vec(r, MAX_LEN)?))
    }
}

impl<'a, T: Decode<'a>, const MAX_LEN: usize> Decode<'a> for Bounded<Box<[T]>, MAX_LEN> {
    fn decode(r: &mut &'a [u8]) -> Result<Self> {
        Ok(Bounded(decode_bounded_vec::<T>(r, MAX_LEN)?.into()))
    }
}

impl<const MAX_CHARS: usize> Encode for Bounded<&'_ str, MAX_CHARS> {
    fn encode(&self, w: impl Write) -> Result<()> {
        encode_str(self.0, MAX_CHARS, w)
    }
}

impl<'a, const MAX_CHARS: usize> Decode<'a> for Bounded<&'a str, MAX_CHARS> {
    fn decode(r: &mut &'a [u8]) -> Result<Self> {
        Ok(Bounded(decode_str(r, MAX_CHARS)?))
    }
}

impl<const MAX_CHARS: usize> Encode for Bounded<String, MAX_CHARS> {
    fn encode(&self, w: impl Write) -> Result<()> {
        encode_str(self.0.as_str(), MAX_CHARS, w)
    }
}

impl<const MAX_CHARS: usize> Decode<'_> for Bounded<String, MAX_CHARS> {
    fn decode(r: &mut &'_ [u8]) -> Result<Self> {
        Ok(Bounded(decode_str(r, MAX_CHARS)?.into()))
    }
}

impl<const MAX_CHARS: usize> Decode<'_> for Bounded<Box<str>, MAX_CHARS> {
    fn decode(r: &mut &'_ [u8]) -> Result<Self> {
        Ok(Bounded(decode_str(r, MAX_CHARS)?.into()))
    }
}

impl<const MAX_BYTES: usize> Encode for Bounded<RawBytes<'_>, MAX_BYTES> {
    fn encode(&self, w: impl Write) -> Result<()> {
        check_len(self.len(), MAX_BYTES)?;
        self.0.encode(w)
    }
}

impl<'a, const MAX_BYTES: usize> Decode<'a> for Bounded<RawBytes<'a>, MAX_BYTES> {
    fn decode(r: &mut &'a [u8]) -> Result<Self> {
        check_len(r.len(), MAX_BYTES)?;
        Ok(Bounded(RawBytes::decode(r)?))
    }
}

impl<'a, const MAX_LEN: usize> Decode<'a> for Bounded<Cow<'a, RawBytes<'a>>, MAX_LEN> {
    fn decode(r: &mut &'a [u8]) -> Result<Self> {
        let Bounded(raw) = Bounded::<RawBytes<'a>, MAX_LEN>::decode(r)?;
        Ok(Bounded(Cow::Owned(raw)))
    }
}
