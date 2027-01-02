use std::fmt;
use std::sync::Arc;

use derive_where::derive_where;
use mcrs_minecraft_data_value::{DataKind, Held, ReadHeld, read_held};
use mcrs_minecraft_resource::{Registered, ResourceKeyBuf, ResourceLocationBuf, TagKeyBuf};
use mcrs_minecraft_resource_id::{Id, Namer, Resolve, ResolveError, Resolver, TagId};
use mcrs_minecraft_wire::{
    Decode, Encode, ErrorKind, FromWire, Result, Sink, VarInt, WireId, WireNames,
};
use serde::de::{self, Deserialize, Deserializer, SeqAccess};
use serde::ser::{Serialize, SerializeSeq, Serializer};

use crate::tags::Tags;

pub trait Inline: Clone + fmt::Debug + PartialEq + Send + Sync + 'static {}

impl<T: Clone + fmt::Debug + PartialEq + Send + Sync + 'static> Inline for T {}

pub trait Refs: Inline + Copy + Eq {
    type Id<R: Registered>: Inline;
    type Set<R: Registered>: Inline;
    type Nbt: Refs<Nbt = Self::Nbt>;
    type Value<T: Checked>: Inline;
}

pub trait Checked: Inline + Resolve<Named: Inline> + FromWire<Wire: Inline> {}

impl<T: Inline + Resolve<Named: Inline> + FromWire<Wire: Inline>> Checked for T {}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Named;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Resolved;

impl Refs for Named {
    type Id<R: Registered> = ResourceKeyBuf<R>;
    type Set<R: Registered> = KeySet<R>;
    type Nbt = Named;
    type Value<T: Checked> = T::Named;
}

impl Refs for Resolved {
    type Id<R: Registered> = Id<R>;
    type Set<R: Registered> = IdSet<R>;
    type Nbt = Resolved;
    type Value<T: Checked> = T;
}

#[derive_where(Clone, Default, PartialEq, Eq, Hash)]
pub enum KeySet<R> {
    Tag(TagKeyBuf<R>),
    #[derive_where(default)]
    List(Box<[ResourceKeyBuf<R>]>),
}

impl<R> KeySet<R> {
    #[must_use]
    pub fn listed(&self) -> Option<&[ResourceKeyBuf<R>]> {
        match self {
            Self::Tag(_) => None,
            Self::List(keys) => Some(keys),
        }
    }
}

impl<R> fmt::Debug for KeySet<R> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            KeySet::Tag(tag) => write!(f, "#{}", tag.as_str()),
            KeySet::List(keys) => f.debug_list().entries(keys.iter()).finish(),
        }
    }
}

impl<R> Serialize for KeySet<R> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            KeySet::Tag(tag) => serializer.collect_str(&format_args!("#{}", tag.as_str())),
            KeySet::List(keys) => match &**keys {
                [key] => key.serialize(serializer),
                keys => {
                    let mut seq = serializer.serialize_seq(Some(keys.len()))?;
                    for key in keys {
                        seq.serialize_element(key)?;
                    }
                    seq.end()
                }
            },
        }
    }
}

fn location<E: de::Error>(text: &str) -> Result<ResourceLocationBuf, E> {
    ResourceLocationBuf::read(text).map_err(E::custom)
}

impl<'de, R> Deserialize<'de> for KeySet<R> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        read_held(deserializer)
    }
}

impl<'de, R> ReadHeld<'de> for KeySet<R> {
    fn read_held<A: SeqAccess<'de>>(mut held: Held<A>) -> Result<Self, A::Error> {
        if held.kind() != DataKind::String {
            return held.read().map(KeySet::List);
        }
        let text = held.read::<String>()?;
        match text.strip_prefix('#') {
            Some(tag) => location(tag).map(|tag| KeySet::Tag(TagKeyBuf::from_location(tag))),
            None => location(&text)
                .map(|key| KeySet::List(Box::new([ResourceKeyBuf::from_location(key)]))),
        }
    }
}

#[derive_where(Clone)]
#[derive_where(PartialEq, Debug; V)]
pub enum Ref<M: Refs, R: Registered, V> {
    Id(M::Id<R>),
    Inline(Arc<V>),
}

impl<R: Registered, V: Serialize> Serialize for Ref<Named, R, V> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Ref::Id(key) => key.serialize(serializer),
            Ref::Inline(value) => value.serialize(serializer),
        }
    }
}

impl<'de, R: Registered, V: Deserialize<'de>> Deserialize<'de> for Ref<Named, R, V> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        read_held(deserializer)
    }
}

impl<'de, R: Registered, V: Deserialize<'de>> ReadHeld<'de> for Ref<Named, R, V> {
    fn read_held<A: SeqAccess<'de>>(mut held: Held<A>) -> Result<Self, A::Error> {
        if held.kind() == DataKind::String {
            location(&held.read::<String>()?).map(|key| Ref::Id(ResourceKeyBuf::from_location(key)))
        } else {
            held.read().map(|inline| Ref::Inline(Arc::new(inline)))
        }
    }
}

impl<R: Registered> Resolve for IdSet<R> {
    type Named = KeySet<R>;

    fn resolve<C: Resolver>(named: KeySet<R>, ctx: &C) -> Result<Self, ResolveError> {
        match named {
            KeySet::Tag(tag) => ctx.tag(&tag).map(IdSet::Tag),
            KeySet::List(keys) => keys
                .iter()
                .enumerate()
                .map(|(at, key)| ctx.id(key).map_err(|e| e.at_index(at)))
                .collect::<Result<_, _>>()
                .map(IdSet::List),
        }
    }

    fn name<C: Namer + Resolver>(&self, names: &C) -> Result<KeySet<R>, ResolveError> {
        match self {
            IdSet::Tag(tag) => names
                .tag_name(*tag)
                .map(|name| KeySet::Tag(TagKeyBuf::from_location(name.clone())))
                .ok_or_else(|| ResolveError::new(format!("no tag is numbered {}", tag.number()))),
            IdSet::List(ids) => ids
                .iter()
                .enumerate()
                .map(|(at, id)| id.name(names).map_err(|e| e.at_index(at)))
                .collect::<Result<_, _>>()
                .map(KeySet::List),
        }
    }
}

impl<R: Registered, V: Resolve<Named: Clone>> Resolve for Ref<Resolved, R, V> {
    type Named = Ref<Named, R, V::Named>;

    fn resolve<C: Resolver>(named: Self::Named, ctx: &C) -> Result<Self, ResolveError> {
        match named {
            Ref::Id(key) => Id::resolve(key, ctx).map(Ref::Id),
            Ref::Inline(value) => V::resolve(Arc::unwrap_or_clone(value), ctx)
                .map(|value| Ref::Inline(Arc::new(value))),
        }
    }

    fn name<C: Namer + Resolver>(&self, names: &C) -> Result<Self::Named, ResolveError> {
        match self {
            Ref::Id(id) => id.name(names).map(Ref::Id),
            Ref::Inline(value) => value.name(names).map(|value| Ref::Inline(Arc::new(value))),
        }
    }
}

#[macro_export]
macro_rules! resolve_as_is {
    ($($value:ty),+ $(,)?) => {$(
        impl $crate::__resource_id::Resolve for $value {
            type Named = Self;

            fn resolve<C: $crate::__resource_id::Resolver>(
                named: Self,
                _: &C,
            ) -> ::core::result::Result<Self, $crate::__resource_id::ResolveError> {
                ::core::result::Result::Ok(named)
            }

            fn name<C: $crate::__resource_id::Namer + $crate::__resource_id::Resolver>(
                &self,
                _: &C,
            ) -> ::core::result::Result<Self, $crate::__resource_id::ResolveError> {
                ::core::result::Result::Ok(::core::clone::Clone::clone(self))
            }
        }

        impl $crate::__wire::FromWire for $value {
            type Wire = Self;

            fn from_wire<C: $crate::__wire::WireNames>(
                wire: Self,
                _: &C,
            ) -> ::core::result::Result<Self, $crate::__resource_id::ResolveError> {
                ::core::result::Result::Ok(wire)
            }

            fn to_wire<C: $crate::__wire::WireNames>(
                &self,
                _: &C,
            ) -> ::core::result::Result<Self, $crate::__resource_id::ResolveError> {
                ::core::result::Result::Ok(::core::clone::Clone::clone(self))
            }
        }
    )+};
}

#[derive_where(Clone, Default, PartialEq, Debug)]
pub enum IdSet<R> {
    Tag(TagId<R>),
    #[derive_where(default)]
    List(Box<[Id<R>]>),
}

impl<R> IdSet<R> {
    pub fn contains(&self, tags: &Tags<R>, id: Id<R>) -> bool {
        match self {
            IdSet::Tag(tag) => tags.contains(*tag, id),
            IdSet::List(ids) => ids.contains(&id),
        }
    }

    pub fn ids<'a>(&'a self, tags: &'a Tags<R>) -> impl Iterator<Item = Id<R>> + 'a {
        let (tag, list) = match self {
            IdSet::Tag(tag) => (Some(tags.members(*tag)), None),
            IdSet::List(ids) => (None, Some(ids.iter().copied())),
        };
        tag.into_iter().flatten().chain(list.into_iter().flatten())
    }

    pub fn members(&self, tags: Option<Tags<R>>) -> Option<Vec<Id<R>>> {
        match self {
            IdSet::List(ids) => Some(ids.to_vec()),
            IdSet::Tag(tag) => Some(tags?.members(*tag).collect()),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Wire;

impl Refs for Wire {
    type Id<R: Registered> = WireId<R>;
    type Set<R: Registered> = WireSet<R>;
    type Nbt = Named;
    type Value<T: Checked> = T::Wire;
}

#[derive_where(Clone, PartialEq, Eq, Debug)]
pub enum WireSet<R> {
    Tag(TagKeyBuf<R>),
    List(Box<[WireId<R>]>),
}

impl<R> WireSet<R> {
    #[must_use]
    pub fn listed(&self) -> Option<&[WireId<R>]> {
        match self {
            Self::Tag(_) => None,
            Self::List(ids) => Some(ids),
        }
    }
}

impl<R: Registered> FromWire for IdSet<R> {
    type Wire = WireSet<R>;

    fn from_wire<C: WireNames>(wire: WireSet<R>, ctx: &C) -> Result<Self, ResolveError> {
        match wire {
            WireSet::Tag(tag) => ctx.tag(&tag).map(IdSet::Tag),
            WireSet::List(ids) => {
                Vec::from_wire(ids.into_vec(), ctx).map(|ids| IdSet::List(ids.into()))
            }
        }
    }

    fn to_wire<C: WireNames>(&self, ctx: &C) -> Result<WireSet<R>, ResolveError> {
        match self {
            IdSet::Tag(tag) => ctx
                .tag_name(*tag)
                .map(|name| WireSet::Tag(TagKeyBuf::from_location(name.clone())))
                .ok_or_else(|| ResolveError::new(format!("no tag is numbered {}", tag.number()))),
            IdSet::List(ids) => Ok(WireSet::List(
                ids.iter().copied().map(WireId::from).collect(),
            )),
        }
    }
}

impl<R: Registered, V: FromWire<Wire: Clone>> FromWire for Ref<Resolved, R, V> {
    type Wire = Ref<Wire, R, V::Wire>;

    fn from_wire<C: WireNames>(wire: Self::Wire, ctx: &C) -> Result<Self, ResolveError> {
        match wire {
            Ref::Id(id) => Id::from_wire(id, ctx).map(Ref::Id),
            Ref::Inline(value) => V::from_wire(Arc::unwrap_or_clone(value), ctx)
                .map(|value| Ref::Inline(Arc::new(value))),
        }
    }

    fn to_wire<C: WireNames>(&self, ctx: &C) -> Result<Self::Wire, ResolveError> {
        match self {
            Ref::Id(id) => Ok(Ref::Id((*id).into())),
            Ref::Inline(value) => value.to_wire(ctx).map(|value| Ref::Inline(Arc::new(value))),
        }
    }
}

fn encode_holder_id(reference: Option<u16>, out: &mut impl Sink) -> Result<()> {
    VarInt(reference.map_or(0, |id| i32::from(id).saturating_add(1))).encode(out)
}

fn decode_holder_id(r: &mut &[u8]) -> Result<Option<u16>> {
    let VarInt(raw) = VarInt::decode(r)?;
    if raw == 0 {
        return Ok(None);
    }
    raw.checked_sub(1)
        .and_then(|id| u16::try_from(id).ok())
        .map(Some)
        .ok_or_else(|| {
            ErrorKind::OutOfRange {
                what: "holder id",
                value: raw,
            }
            .into()
        })
}

impl<R: Registered, V: Encode> Encode for Ref<Wire, R, V> {
    fn encode(&self, out: &mut impl Sink) -> Result<()> {
        match self {
            Ref::Id(id) => encode_holder_id(Some(id.number()), out),
            Ref::Inline(value) => {
                encode_holder_id(None, out)?;
                value.encode(out)
            }
        }
    }
}

impl<'a, R: Registered, V: Decode<'a>> Decode<'a> for Ref<Wire, R, V> {
    fn decode(r: &mut &'a [u8]) -> Result<Self> {
        Ok(match decode_holder_id(r)? {
            Some(id) => Ref::Id(WireId::new(id)),
            None => Ref::Inline(Arc::new(V::decode(r)?)),
        })
    }
}

impl<R> Encode for WireSet<R> {
    fn encode(&self, out: &mut impl Sink) -> Result<()> {
        match self {
            WireSet::Tag(tag) => {
                VarInt(0).encode(out)?;
                tag.location().encode(out)
            }
            WireSet::List(ids) => {
                let len = ids.len().saturating_add(1);
                let max = i32::MAX as usize;
                let len = i32::try_from(len).map_err(|_| ErrorKind::TooLong { len, max })?;
                VarInt(len).encode(out)?;
                for id in ids {
                    id.encode(out)?;
                }
                Ok(())
            }
        }
    }
}

impl<R> Decode<'_> for WireSet<R> {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        let raw = VarInt::decode(r)?.0;
        let Ok(raw) = usize::try_from(raw) else {
            return Err(ErrorKind::NegativeLength(raw).into());
        };
        if raw == 0 {
            return Ok(WireSet::Tag(TagKeyBuf::from_location(
                ResourceLocationBuf::decode(r)?,
            )));
        }
        let len = raw.saturating_sub(1);
        let mut ids = Vec::with_capacity(len.min(r.len()));
        for _ in 0..len {
            ids.push(WireId::decode(r)?);
        }
        Ok(WireSet::List(ids.into()))
    }
}
