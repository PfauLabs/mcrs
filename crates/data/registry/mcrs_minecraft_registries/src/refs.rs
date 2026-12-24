use std::fmt;
use std::io::Write;
use std::marker::PhantomData;
use std::sync::Arc;

use derive_where::derive_where;
use mcrs_minecraft_dispatch::{
    Buffered, BufferedDeserializer, MapFormDeserializer, SeqFormDeserializer,
};
use mcrs_minecraft_resource::{Registered, ResourceKeyBuf, ResourceLocationBuf, TagKeyBuf};
use mcrs_minecraft_resource_id::{Id, Namer, Resolve, ResolveError, Resolver, TagId};
use mcrs_minecraft_wire::{
    Context, Decode, Encode, ErrorKind, FromWire, Result, VarInt, WireId, WireNames,
};
use serde::de::{self, Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};
use serde::ser::{Serialize, SerializeSeq, Serializer};

use crate::static_key::StaticEntry;
use crate::tags::Tags;

pub trait Inline: Clone + fmt::Debug + PartialEq + Send + Sync + 'static {}

impl<T: Clone + fmt::Debug + PartialEq + Send + Sync + 'static> Inline for T {}

pub trait Refs: Inline + Copy + Eq {
    type Id<R: Registered>: Inline;
    type Set<R: Registered>: Inline;
    type Nbt: Refs<Nbt = Self::Nbt>;
    type Value<T: Checked>: Inline;

    fn id_of<R: StaticEntry>(entry: R) -> Self::Id<R>;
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

    fn id_of<R: StaticEntry>(entry: R) -> ResourceKeyBuf<R> {
        ResourceKeyBuf::from_location(entry.location().to_buf())
    }
}

impl Refs for Resolved {
    type Id<R: Registered> = Id<R>;
    type Set<R: Registered> = IdSet<R>;
    type Nbt = Resolved;
    type Value<T: Checked> = T;

    fn id_of<R: StaticEntry>(entry: R) -> Id<R> {
        entry.id()
    }
}

#[derive_where(Clone, Default, PartialEq, Eq, Hash)]
pub enum KeySet<R> {
    Tag(TagKeyBuf<R>),
    #[derive_where(default)]
    List(Box<[ResourceKeyBuf<R>]>),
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
        struct SetVisitor<R> {
            human_readable: bool,
            registry: PhantomData<fn() -> R>,
        }

        impl<'de, R> Visitor<'de> for SetVisitor<R> {
            type Value = KeySet<R>;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a #tag, an identifier or a list of identifiers")
            }

            fn visit_str<E: de::Error>(self, text: &str) -> Result<KeySet<R>, E> {
                match text.strip_prefix('#') {
                    Some(tag) => {
                        location(tag).map(|tag| KeySet::Tag(TagKeyBuf::from_location(tag)))
                    }
                    None => location(text)
                        .map(|key| KeySet::List(Box::new([ResourceKeyBuf::from_location(key)]))),
                }
            }

            fn visit_seq<A: SeqAccess<'de>>(self, seq: A) -> Result<KeySet<R>, A::Error> {
                let keys = Vec::<ResourceKeyBuf<R>>::deserialize(SeqFormDeserializer::new(
                    seq,
                    self.human_readable,
                ))?;
                Ok(KeySet::List(keys.into_boxed_slice()))
            }
        }

        let human_readable = deserializer.is_human_readable();
        deserializer.deserialize_any(SetVisitor {
            human_readable,
            registry: PhantomData,
        })
    }
}

#[derive_where(Clone)]
#[derive_where(PartialEq, Debug; V)]
pub enum Ref<M: Refs, R: Registered, V> {
    Id(M::Id<R>),
    Inline(Arc<V>),
}

impl<M: Refs, R: StaticEntry, V> Ref<M, R, V> {
    pub fn of(entry: R) -> Self {
        Ref::Id(M::id_of(entry))
    }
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
        struct RefVisitor<R, V> {
            human_readable: bool,
            shape: PhantomData<fn() -> (R, V)>,
        }

        impl<'de, R: Registered, V: Deserialize<'de>> RefVisitor<R, V> {
            fn inline<D: Deserializer<'de>>(deserializer: D) -> Result<Ref<Named, R, V>, D::Error> {
                V::deserialize(deserializer).map(|value| Ref::Inline(Arc::new(value)))
            }

            fn scalar<E: de::Error>(self, value: Buffered) -> Result<Ref<Named, R, V>, E> {
                Self::inline(BufferedDeserializer::new(value, self.human_readable))
            }
        }

        impl<'de, R: Registered, V: Deserialize<'de>> Visitor<'de> for RefVisitor<R, V> {
            type Value = Ref<Named, R, V>;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("an identifier or an inline value")
            }

            fn visit_str<E: de::Error>(self, text: &str) -> Result<Self::Value, E> {
                location(text).map(|key| Ref::Id(ResourceKeyBuf::from_location(key)))
            }

            fn visit_bool<E: de::Error>(self, v: bool) -> Result<Self::Value, E> {
                self.scalar(Buffered::Bool(v))
            }

            fn visit_u64<E: de::Error>(self, v: u64) -> Result<Self::Value, E> {
                self.scalar(Buffered::U64(v))
            }

            fn visit_i64<E: de::Error>(self, v: i64) -> Result<Self::Value, E> {
                self.scalar(Buffered::I64(v))
            }

            fn visit_f64<E: de::Error>(self, v: f64) -> Result<Self::Value, E> {
                self.scalar(Buffered::F64(v))
            }

            fn visit_seq<A: SeqAccess<'de>>(self, seq: A) -> Result<Self::Value, A::Error> {
                Self::inline(SeqFormDeserializer::new(seq, self.human_readable))
            }

            fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
                Self::inline(MapFormDeserializer::new(map, self.human_readable))
            }
        }

        let human_readable = deserializer.is_human_readable();
        deserializer.deserialize_any(RefVisitor {
            human_readable,
            shape: PhantomData,
        })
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

    fn name<C: Namer>(&self, names: &C) -> Result<KeySet<R>, ResolveError> {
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

    fn name<C: Namer>(&self, names: &C) -> Result<Self::Named, ResolveError> {
        match self {
            Ref::Id(id) => id.name(names).map(Ref::Id),
            Ref::Inline(value) => value.name(names).map(|value| Ref::Inline(Arc::new(value))),
        }
    }
}

#[macro_export]
macro_rules! resolve_as_is {
    ($($value:ty),+ $(,)?) => {$(
        impl $crate::Resolve for $value {
            type Named = Self;

            fn resolve<C: $crate::Resolver>(
                named: Self,
                _: &C,
            ) -> ::core::result::Result<Self, $crate::ResolveError> {
                ::core::result::Result::Ok(named)
            }

            fn name<C: $crate::Namer>(
                &self,
                _: &C,
            ) -> ::core::result::Result<Self, $crate::ResolveError> {
                ::core::result::Result::Ok(::core::clone::Clone::clone(self))
            }
        }

        impl $crate::FromWire for $value {
            type Wire = Self;

            fn from_wire<C: $crate::WireNames>(
                wire: Self,
                _: &C,
            ) -> ::core::result::Result<Self, $crate::ResolveError> {
                ::core::result::Result::Ok(wire)
            }

            fn to_wire<C: $crate::WireNames>(
                &self,
                _: &C,
            ) -> ::core::result::Result<Self, $crate::ResolveError> {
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

    fn id_of<R: StaticEntry>(entry: R) -> WireId<R> {
        entry.id().into()
    }
}

#[derive_where(Clone, PartialEq, Eq, Debug)]
pub enum WireSet<R> {
    Tag(TagKeyBuf<R>),
    List(Box<[WireId<R>]>),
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

fn encode_holder_id(reference: Option<u16>, w: impl Write) -> Result<()> {
    VarInt(reference.map_or(0, |id| i32::from(id).saturating_add(1))).encode(w)
}

fn decode_holder_id(r: &mut &[u8]) -> Result<Option<u16>> {
    let VarInt(raw) = VarInt::decode(r)?;
    if raw == 0 {
        return Ok(None);
    }
    raw.checked_sub(1)
        .and_then(|id| u16::try_from(id).ok())
        .map(Some)
        .with_context(|| format!("holder id {raw} is outside 0..=65536"))
}

impl<R: Registered, V: Encode> Encode for Ref<Wire, R, V> {
    fn encode(&self, mut w: impl Write) -> Result<()> {
        match self {
            Ref::Id(id) => encode_holder_id(Some(id.number()), w),
            Ref::Inline(value) => {
                encode_holder_id(None, &mut w)?;
                value.encode(w)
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
    fn encode(&self, mut w: impl Write) -> Result<()> {
        match self {
            WireSet::Tag(tag) => {
                VarInt(0).encode(&mut w)?;
                tag.location().encode(w)
            }
            WireSet::List(ids) => {
                let len = ids.len().saturating_add(1);
                let max = i32::MAX as usize;
                let len = i32::try_from(len).map_err(|_| ErrorKind::TooLong { len, max })?;
                VarInt(len).encode(&mut w)?;
                for id in ids {
                    id.encode(&mut w)?;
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
