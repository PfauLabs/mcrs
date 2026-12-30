use alloc::borrow::ToOwned;
use alloc::boxed::Box;
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::any::type_name;
use core::cmp::Ordering;
use core::fmt;
use core::hash::{Hash, Hasher};
use core::marker::PhantomData;

use mcrs_minecraft_resource::{
    Registered, ResourceKeyBuf, ResourceLocation, ResourceLocationBuf, TagKeyBuf,
};

use crate::ResolveError;

macro_rules! dense_id {
    ($name:ident) => {
        impl<R> $name<R> {
            pub const fn checked(number: u16, len: usize) -> Option<Self> {
                if (number as usize) < len {
                    Some(Self {
                        number,
                        registry: PhantomData,
                    })
                } else {
                    None
                }
            }

            pub const fn number(self) -> u16 {
                self.number
            }

            pub const fn index(self) -> usize {
                self.number as usize
            }
        }

        impl<R> Clone for $name<R> {
            fn clone(&self) -> Self {
                *self
            }
        }

        impl<R> Copy for $name<R> {}

        impl<R> PartialEq for $name<R> {
            fn eq(&self, other: &Self) -> bool {
                self.number == other.number
            }
        }

        impl<R> Eq for $name<R> {}

        impl<R> PartialOrd for $name<R> {
            fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
                Some(self.cmp(other))
            }
        }

        impl<R> Ord for $name<R> {
            fn cmp(&self, other: &Self) -> Ordering {
                self.number.cmp(&other.number)
            }
        }

        impl<R> Hash for $name<R> {
            fn hash<H: Hasher>(&self, state: &mut H) {
                self.number.hash(state);
            }
        }

        impl<R> fmt::Debug for $name<R> {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "{}({})", stringify!($name), self.number)
            }
        }
    };
}

pub struct Id<R> {
    number: u16,
    registry: PhantomData<fn() -> R>,
}

pub struct TagId<R> {
    number: u16,
    registry: PhantomData<fn() -> R>,
}

dense_id!(Id);
dense_id!(TagId);

impl<R> Id<R> {
    pub fn narrow(self) -> Result<u8, NarrowError> {
        u8::try_from(self.number).map_err(|_| NarrowError {
            registry: type_name::<R>().to_owned(),
            id: self.number,
            bits: u8::BITS,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NarrowError {
    pub registry: String,
    pub id: u16,
    pub bits: u32,
}

impl fmt::Display for NarrowError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "id {} of registry {} does not fit in {} bits",
            self.id, self.registry, self.bits
        )
    }
}

impl core::error::Error for NarrowError {}

pub trait Resolver {
    fn id<R: Registered>(&self, key: &ResourceKeyBuf<R>) -> Result<Id<R>, ResolveError>;

    fn tag<R: Registered>(&self, tag: &TagKeyBuf<R>) -> Result<TagId<R>, ResolveError>;

    fn number_in(&self, registry: ResourceLocation<'_>, name: ResourceLocation<'_>) -> Option<u16>;

    fn tag_number_in(
        &self,
        registry: ResourceLocation<'_>,
        name: ResourceLocation<'_>,
    ) -> Option<u16>;
}

pub trait Namer {
    fn name<R: Registered>(&self, id: Id<R>) -> Option<&ResourceLocationBuf>;

    fn tag_name<R: Registered>(&self, tag: TagId<R>) -> Option<&ResourceLocationBuf>;

    fn name_in(&self, registry: ResourceLocation<'_>, number: u16) -> Option<ResourceLocation<'_>>;

    fn tag_name_in(
        &self,
        registry: ResourceLocation<'_>,
        number: u16,
    ) -> Option<ResourceLocation<'_>>;
}

pub trait Resolve: Sized {
    type Named;

    fn resolve<C: Resolver>(named: Self::Named, ctx: &C) -> Result<Self, ResolveError>;

    fn name<C: Namer + Resolver>(&self, names: &C) -> Result<Self::Named, ResolveError>;
}

impl<R: Registered> Resolve for Id<R> {
    type Named = ResourceKeyBuf<R>;

    fn resolve<C: Resolver>(named: ResourceKeyBuf<R>, ctx: &C) -> Result<Self, ResolveError> {
        ctx.id(&named)
    }

    fn name<C: Namer + Resolver>(&self, names: &C) -> Result<ResourceKeyBuf<R>, ResolveError> {
        names
            .name(*self)
            .map(|name| ResourceKeyBuf::from_location(name.clone()))
            .ok_or_else(|| ResolveError::new(format!("no entry is numbered {}", self.number())))
    }
}

impl<T: Resolve> Resolve for Option<T> {
    type Named = Option<T::Named>;

    fn resolve<C: Resolver>(named: Self::Named, ctx: &C) -> Result<Self, ResolveError> {
        named.map(|value| T::resolve(value, ctx)).transpose()
    }

    fn name<C: Namer + Resolver>(&self, names: &C) -> Result<Self::Named, ResolveError> {
        self.as_ref().map(|value| value.name(names)).transpose()
    }
}

impl<T: Resolve> Resolve for Vec<T> {
    type Named = Vec<T::Named>;

    fn resolve<C: Resolver>(named: Self::Named, ctx: &C) -> Result<Self, ResolveError> {
        named
            .into_iter()
            .enumerate()
            .map(|(at, value)| T::resolve(value, ctx).map_err(|e| e.at_index(at)))
            .collect()
    }

    fn name<C: Namer + Resolver>(&self, names: &C) -> Result<Self::Named, ResolveError> {
        self.iter()
            .enumerate()
            .map(|(at, value)| value.name(names).map_err(|e| e.at_index(at)))
            .collect()
    }
}

impl<K: Ord + Clone + fmt::Display, V: Resolve> Resolve for BTreeMap<K, V> {
    type Named = BTreeMap<K, V::Named>;

    fn resolve<C: Resolver>(named: Self::Named, ctx: &C) -> Result<Self, ResolveError> {
        named
            .into_iter()
            .map(|(key, value)| match V::resolve(value, ctx) {
                Ok(value) => Ok((key, value)),
                Err(error) => Err(error.at(&key)),
            })
            .collect()
    }

    fn name<C: Namer + Resolver>(&self, names: &C) -> Result<Self::Named, ResolveError> {
        self.iter()
            .map(|(key, value)| Ok((key.clone(), value.name(names).map_err(|e| e.at(key))?)))
            .collect()
    }
}

impl<T: Resolve, const N: usize> Resolve for [T; N] {
    type Named = [T::Named; N];

    fn resolve<C: Resolver>(named: Self::Named, ctx: &C) -> Result<Self, ResolveError> {
        let values: Vec<T> = Vec::resolve(named.into(), ctx)?;
        values
            .try_into()
            .map_err(|_| ResolveError::new(format!("expected {N} values")))
    }

    fn name<C: Namer + Resolver>(&self, names: &C) -> Result<Self::Named, ResolveError> {
        let values: Vec<T::Named> = self
            .iter()
            .enumerate()
            .map(|(at, value)| value.name(names).map_err(|e| e.at_index(at)))
            .collect::<Result<_, _>>()?;
        values
            .try_into()
            .map_err(|_| ResolveError::new(format!("expected {N} values")))
    }
}

impl<T: Resolve> Resolve for Box<T> {
    type Named = Box<T::Named>;

    fn resolve<C: Resolver>(named: Self::Named, ctx: &C) -> Result<Self, ResolveError> {
        T::resolve(*named, ctx).map(Box::new)
    }

    fn name<C: Namer + Resolver>(&self, names: &C) -> Result<Self::Named, ResolveError> {
        (**self).name(names).map(Box::new)
    }
}
