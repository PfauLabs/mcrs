use std::fmt;
use std::marker::PhantomData;

use mcrs_minecraft_resource::{
    DEFAULT_NAMESPACE, ResourceLocation, ResourceLocationBuf, unknown_entry,
};
use serde::de::{
    DeserializeSeed, EnumAccess, Error as _, IntoDeserializer, SeqAccess, Unexpected,
    VariantAccess, Visitor,
};
use serde::{Deserialize, Deserializer, forward_to_deserialize_any};

use crate::held::Held;

pub fn tagged<'de, T: Deserialize<'de>, A: SeqAccess<'de>>(
    mut held: Held<A>,
    tag: &'static str,
) -> Result<T, A::Error> {
    held.read_seed(Choice {
        by: Tag(tag),
        read: PhantomData,
    })
}

pub fn of_registry<'de, T: Deserialize<'de>, A: SeqAccess<'de>>(
    mut held: Held<A>,
    tag: &'static str,
    lookup: Lookup,
) -> Result<T, A::Error> {
    held.read_seed(Choice {
        by: Entry { tag, lookup },
        read: PhantomData,
    })
}

pub fn untagged<'de, T: Deserialize<'de>, A: SeqAccess<'de>>(
    mut held: Held<A>,
    variants: u32,
    expecting: &'static str,
) -> Result<T, A::Error> {
    (0..variants)
        .find_map(|index| {
            held.read_seed(Choice {
                by: Index(index),
                read: PhantomData,
            })
            .ok()
        })
        .ok_or_else(|| A::Error::custom(expecting))
}

struct Choice<B, T> {
    by: B,
    read: PhantomData<fn() -> T>,
}

impl<'de, B, T: Deserialize<'de>> DeserializeSeed<'de> for Choice<B, T>
where
    B: Choose,
{
    type Value = T;

    fn deserialize<D: Deserializer<'de>>(self, held: D) -> Result<T, D::Error> {
        T::deserialize(Chooser { by: self.by, held })
    }
}

trait Choose {
    fn choose<'de, D: Deserializer<'de>, V: Visitor<'de>>(
        self,
        held: D,
        variants: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, D::Error>;
}

struct Chooser<B, D> {
    by: B,
    held: D,
}

impl<'de, B: Choose, D: Deserializer<'de>> Deserializer<'de> for Chooser<B, D> {
    type Error = D::Error;

    fn deserialize_any<V: Visitor<'de>>(self, _visitor: V) -> Result<V::Value, D::Error> {
        Err(D::Error::custom("a chosen variant is read as an enum"))
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        _name: &'static str,
        variants: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, D::Error> {
        self.by.choose(self.held, variants, visitor)
    }

    fn is_human_readable(&self) -> bool {
        self.held.is_human_readable()
    }

    forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string bytes byte_buf
        option unit unit_struct newtype_struct seq tuple tuple_struct map struct identifier
        ignored_any
    }
}

struct Tag(&'static str);

impl Choose for Tag {
    fn choose<'de, D: Deserializer<'de>, V: Visitor<'de>>(
        self,
        held: D,
        variants: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, D::Error> {
        held.deserialize_enum(self.0, variants, visitor)
    }
}

struct Index(u32);

impl Choose for Index {
    fn choose<'de, D: Deserializer<'de>, V: Visitor<'de>>(
        self,
        held: D,
        _variants: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, D::Error> {
        visitor.visit_enum(Attempt {
            index: self.0,
            held,
        })
    }
}

struct Attempt<D> {
    index: u32,
    held: D,
}

impl<'de, D: Deserializer<'de>> EnumAccess<'de> for Attempt<D> {
    type Error = D::Error;
    type Variant = Self;

    fn variant_seed<V: DeserializeSeed<'de>>(self, seed: V) -> Result<(V::Value, Self), D::Error> {
        Ok((
            seed.deserialize(u64::from(self.index).into_deserializer())?,
            self,
        ))
    }
}

impl<'de, D: Deserializer<'de>> VariantAccess<'de> for Attempt<D> {
    type Error = D::Error;

    fn unit_variant(self) -> Result<(), D::Error> {
        Err(D::Error::invalid_type(
            Unexpected::NewtypeVariant,
            &"unit variant",
        ))
    }

    fn newtype_variant_seed<T: DeserializeSeed<'de>>(self, seed: T) -> Result<T::Value, D::Error> {
        seed.deserialize(self.held)
    }

    fn tuple_variant<V: Visitor<'de>>(self, len: usize, visitor: V) -> Result<V::Value, D::Error> {
        self.held.deserialize_tuple(len, visitor)
    }

    fn struct_variant<V: Visitor<'de>>(
        self,
        fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, D::Error> {
        self.held.deserialize_struct("", fields, visitor)
    }
}

#[derive(Clone, Copy)]
pub struct Lookup {
    pub registry: ResourceLocation<'static>,
    pub variant: fn(&str) -> Option<&'static str>,
    pub is_known: fn(&str) -> bool,
}

impl Lookup {
    pub(crate) fn is_open(self, id: &ResourceLocationBuf) -> bool {
        id.namespace() != DEFAULT_NAMESPACE
            && !(self.is_known)(id.as_str())
            && (self.variant)(id.as_str()).is_none()
    }

    fn find<E: serde::de::Error>(self, name: &str) -> Result<&'static str, E> {
        if let Some(variant) = (self.variant)(name) {
            return Ok(variant);
        }
        let location = ResourceLocationBuf::read(name).map_err(E::custom)?;
        if let Some(variant) = (self.variant)(location.as_str()) {
            return Ok(variant);
        }
        let registry = self.registry;
        Err(if (self.is_known)(location.as_str()) {
            E::custom(format_args!("{location} is not supported by {registry}"))
        } else {
            E::custom(unknown_entry(registry, &location))
        })
    }
}

struct Entry {
    tag: &'static str,
    lookup: Lookup,
}

impl Choose for Entry {
    fn choose<'de, D: Deserializer<'de>, V: Visitor<'de>>(
        self,
        held: D,
        variants: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, D::Error> {
        let lookup = self.lookup;
        held.deserialize_enum(
            self.tag,
            variants,
            Found {
                lookup,
                to: visitor,
            },
        )
    }
}

struct Found<T> {
    lookup: Lookup,
    to: T,
}

impl<'de, V: Visitor<'de>> Visitor<'de> for Found<V> {
    type Value = V::Value;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        self.to.expecting(f)
    }

    fn visit_enum<A: EnumAccess<'de>>(self, access: A) -> Result<V::Value, A::Error> {
        self.to.visit_enum(Found {
            lookup: self.lookup,
            to: access,
        })
    }
}

impl<'de, A: EnumAccess<'de>> EnumAccess<'de> for Found<A> {
    type Error = A::Error;
    type Variant = A::Variant;

    fn variant_seed<V: DeserializeSeed<'de>>(
        self,
        seed: V,
    ) -> Result<(V::Value, A::Variant), A::Error> {
        self.to.variant_seed(FoundName {
            lookup: self.lookup,
            seed,
        })
    }
}

struct FoundName<S> {
    lookup: Lookup,
    seed: S,
}

impl<'de, S: DeserializeSeed<'de>> DeserializeSeed<'de> for FoundName<S> {
    type Value = S::Value;

    fn deserialize<D: Deserializer<'de>>(self, name: D) -> Result<S::Value, D::Error> {
        name.deserialize_str(self)
    }
}

impl<'de, S: DeserializeSeed<'de>> Visitor<'de> for FoundName<S> {
    type Value = S::Value;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("the name of a registry entry")
    }

    fn visit_str<E: serde::de::Error>(self, name: &str) -> Result<S::Value, E> {
        let variant = self.lookup.find::<E>(name)?;
        self.seed.deserialize(variant.into_deserializer())
    }
}
