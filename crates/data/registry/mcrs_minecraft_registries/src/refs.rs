use std::fmt;
use std::marker::PhantomData;
use std::sync::Arc;

use derive_where::derive_where;
use mcrs_minecraft_resource::{Registered, ResourceKeyBuf, ResourceLocationBuf, TagKeyBuf};
use mcrs_minecraft_resource_id::{Id, Namer, Resolve, ResolveError, Resolver};
use mcrs_minecraft_wire::FromWire;
use serde::de::value::{
    BoolDeserializer, F64Deserializer, I64Deserializer, MapAccessDeserializer,
    SeqAccessDeserializer, U64Deserializer,
};
use serde::de::{self, Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};
use serde::ser::{Serialize, SerializeSeq, Serializer};

use crate::static_key::StaticEntry;
use crate::tags::IdSet;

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
        struct SetVisitor<R>(PhantomData<fn() -> R>);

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
                let keys = Vec::<ResourceKeyBuf<R>>::deserialize(SeqAccessDeserializer::new(seq))?;
                Ok(KeySet::List(keys.into_boxed_slice()))
            }
        }

        deserializer.deserialize_any(SetVisitor(PhantomData))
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
        struct RefVisitor<R, V>(PhantomData<fn() -> (R, V)>);

        impl<'de, R: Registered, V: Deserialize<'de>> RefVisitor<R, V> {
            fn inline<D: Deserializer<'de>>(deserializer: D) -> Result<Ref<Named, R, V>, D::Error> {
                V::deserialize(deserializer).map(|value| Ref::Inline(Arc::new(value)))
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
                Self::inline(BoolDeserializer::new(v))
            }

            fn visit_u64<E: de::Error>(self, v: u64) -> Result<Self::Value, E> {
                Self::inline(U64Deserializer::new(v))
            }

            fn visit_i64<E: de::Error>(self, v: i64) -> Result<Self::Value, E> {
                Self::inline(I64Deserializer::new(v))
            }

            fn visit_f64<E: de::Error>(self, v: f64) -> Result<Self::Value, E> {
                Self::inline(F64Deserializer::new(v))
            }

            fn visit_seq<A: SeqAccess<'de>>(self, seq: A) -> Result<Self::Value, A::Error> {
                Self::inline(SeqAccessDeserializer::new(seq))
            }

            fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
                Self::inline(MapAccessDeserializer::new(map))
            }
        }

        deserializer.deserialize_any(RefVisitor(PhantomData))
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
