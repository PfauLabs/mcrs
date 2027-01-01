use alloc::boxed::Box;
use core::fmt;
use core::ops::Deref;

#[cfg(feature = "resource")]
use mcrs_minecraft_resource_id::{Namer, Resolve, ResolveError, Resolver};

use crate::{Decode, Encode, Result, Sink};
#[cfg(feature = "resource")]
use crate::{FromWire, WireNames};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Bounded<T, const MAX: usize>(pub T);

pub trait EncodeWithin {
    fn encode_within(&self, max: usize, out: &mut impl Sink) -> Result<()>;
}

pub trait DecodeWithin<'a>: Sized {
    fn decode_within(max: usize, input: &mut &'a [u8]) -> Result<Self>;
}

impl<T: EncodeWithin, const MAX: usize> Encode for Bounded<T, MAX> {
    #[inline]
    fn encode(&self, out: &mut impl Sink) -> Result<()> {
        self.0.encode_within(MAX, out)
    }
}

impl<'a, T: DecodeWithin<'a>, const MAX: usize> Decode<'a> for Bounded<T, MAX> {
    #[inline]
    fn decode(input: &mut &'a [u8]) -> Result<Self> {
        T::decode_within(MAX, input).map(Bounded)
    }
}

impl<T: EncodeWithin + ?Sized> EncodeWithin for &T {
    #[inline]
    fn encode_within(&self, max: usize, out: &mut impl Sink) -> Result<()> {
        (**self).encode_within(max, out)
    }
}

impl<T: EncodeWithin + ?Sized> EncodeWithin for Box<T> {
    #[inline]
    fn encode_within(&self, max: usize, out: &mut impl Sink) -> Result<()> {
        (**self).encode_within(max, out)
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

impl<T: fmt::Display, const MAX: usize> fmt::Display for Bounded<T, MAX> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

#[cfg(feature = "resource")]
impl<T: Resolve, const MAX: usize> Resolve for Bounded<T, MAX> {
    type Named = Bounded<T::Named, MAX>;

    fn resolve<C: Resolver>(named: Self::Named, ctx: &C) -> Result<Self, ResolveError> {
        T::resolve(named.0, ctx).map(Bounded)
    }

    fn name<C: Namer + Resolver>(&self, names: &C) -> Result<Self::Named, ResolveError> {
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
