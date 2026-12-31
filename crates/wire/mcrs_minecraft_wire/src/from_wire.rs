use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use mcrs_minecraft_resource::{Registered, ResourceLocationBuf};
use mcrs_minecraft_resource_id::{Id, Namer, ResolveError, Resolver};

use crate::WireId;

pub trait BlockStates {
    fn block_state(
        &self,
        id: u16,
    ) -> Result<(ResourceLocationBuf, Vec<(String, String)>), ResolveError>;

    fn block_state_id(
        &self,
        block: &ResourceLocationBuf,
        properties: &[(&str, &str)],
    ) -> Result<u16, ResolveError>;
}

pub trait WireNames: Resolver + Namer + BlockStates {}

impl<C: Resolver + Namer + BlockStates> WireNames for C {}

pub trait FromWire: Sized {
    type Wire;

    fn from_wire<C: WireNames>(wire: Self::Wire, ctx: &C) -> Result<Self, ResolveError>;

    fn to_wire<C: WireNames>(&self, ctx: &C) -> Result<Self::Wire, ResolveError>;
}

impl<R: Registered> FromWire for Id<R> {
    type Wire = WireId<R>;

    fn from_wire<C: WireNames>(wire: WireId<R>, ctx: &C) -> Result<Self, ResolveError> {
        Id::checked(wire.number(), usize::from(u16::MAX) + 1)
            .filter(|&id| ctx.name(id).is_some())
            .ok_or_else(|| {
                ResolveError::new(format!(
                    "registry {} has no id {}",
                    R::REGISTRY,
                    wire.number()
                ))
            })
    }

    fn to_wire<C: WireNames>(&self, _: &C) -> Result<WireId<R>, ResolveError> {
        Ok((*self).into())
    }
}

impl<T: FromWire> FromWire for Option<T> {
    type Wire = Option<T::Wire>;

    fn from_wire<C: WireNames>(wire: Self::Wire, ctx: &C) -> Result<Self, ResolveError> {
        wire.map(|value| T::from_wire(value, ctx)).transpose()
    }

    fn to_wire<C: WireNames>(&self, ctx: &C) -> Result<Self::Wire, ResolveError> {
        self.as_ref().map(|value| value.to_wire(ctx)).transpose()
    }
}

impl<T: FromWire> FromWire for Vec<T> {
    type Wire = Vec<T::Wire>;

    fn from_wire<C: WireNames>(wire: Self::Wire, ctx: &C) -> Result<Self, ResolveError> {
        wire.into_iter()
            .enumerate()
            .map(|(at, value)| T::from_wire(value, ctx).map_err(|e| e.at_index(at)))
            .collect()
    }

    fn to_wire<C: WireNames>(&self, ctx: &C) -> Result<Self::Wire, ResolveError> {
        slice_to_wire(self, ctx)
    }
}

fn slice_to_wire<T: FromWire, C: WireNames>(
    values: &[T],
    ctx: &C,
) -> Result<Vec<T::Wire>, ResolveError> {
    values
        .iter()
        .enumerate()
        .map(|(at, value)| value.to_wire(ctx).map_err(|e| e.at_index(at)))
        .collect()
}

impl<T: FromWire, const N: usize> FromWire for [T; N] {
    type Wire = [T::Wire; N];

    fn from_wire<C: WireNames>(wire: Self::Wire, ctx: &C) -> Result<Self, ResolveError> {
        let values: Vec<T> = Vec::from_wire(wire.into(), ctx)?;
        values
            .try_into()
            .map_err(|_| ResolveError::new(format!("expected {N} values")))
    }

    fn to_wire<C: WireNames>(&self, ctx: &C) -> Result<Self::Wire, ResolveError> {
        slice_to_wire(self, ctx)?
            .try_into()
            .map_err(|_| ResolveError::new(format!("expected {N} values")))
    }
}

impl<T: FromWire> FromWire for Box<T> {
    type Wire = Box<T::Wire>;

    fn from_wire<C: WireNames>(wire: Self::Wire, ctx: &C) -> Result<Self, ResolveError> {
        T::from_wire(*wire, ctx).map(Box::new)
    }

    fn to_wire<C: WireNames>(&self, ctx: &C) -> Result<Self::Wire, ResolveError> {
        (**self).to_wire(ctx).map(Box::new)
    }
}

#[macro_export]
macro_rules! wire_as_named {
    (impl<$($param:ident $(: $bound:path)?),+> $value:ty) => {
        $crate::wire_as_named!(@impl [$($param $(: $bound)?),+] $value);
    };
    ($value:ty) => {
        $crate::wire_as_named!(@impl [] $value);
    };
    (@impl [$($generics:tt)*] $value:ty) => {
        impl<$($generics)*> $crate::FromWire for $value
        where
            $value: $crate::__private::Resolve,
        {
            type Wire = <$value as $crate::__private::Resolve>::Named;

            fn from_wire<C: $crate::WireNames>(
                wire: Self::Wire,
                ctx: &C,
            ) -> ::core::result::Result<Self, $crate::__private::ResolveError> {
                <$value as $crate::__private::Resolve>::resolve(wire, ctx)
            }

            fn to_wire<C: $crate::WireNames>(
                &self,
                ctx: &C,
            ) -> ::core::result::Result<Self::Wire, $crate::__private::ResolveError> {
                <$value as $crate::__private::Resolve>::name(self, ctx)
            }
        }
    };
}
