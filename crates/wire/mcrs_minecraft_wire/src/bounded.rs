use std::fmt::Display;
use std::ops::Deref;

#[cfg(feature = "resource")]
use mcrs_minecraft_resource_id::{Namer, Resolve, ResolveError, Resolver};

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
