use serde::{Deserialize, Serialize, de};

use mcrs_minecraft_nbt::{ARRAY_MARKER, BYTE_ARRAY_MARKER, INT_ARRAY_MARKER, LONG_ARRAY_MARKER};

pub(crate) const LIST_MARKER: &str = "nbt:list";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArrayKind {
    Byte,
    Int,
    Long,
}

impl ArrayKind {
    pub const fn marker(self) -> &'static str {
        match self {
            ArrayKind::Byte => BYTE_ARRAY_MARKER,
            ArrayKind::Int => INT_ARRAY_MARKER,
            ArrayKind::Long => LONG_ARRAY_MARKER,
        }
    }

    pub const fn width(self) -> usize {
        match self {
            ArrayKind::Byte => 1,
            ArrayKind::Int => 4,
            ArrayKind::Long => 8,
        }
    }

    pub fn serialize<T: Serialize + ?Sized, S: serde::Serializer>(
        self,
        items: &T,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        serializer.serialize_newtype_variant(ARRAY_MARKER, 0, self.marker(), items)
    }
}

pub fn as_byte_array<T: Serialize + ?Sized, S: serde::Serializer>(
    items: &T,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    ArrayKind::Byte.serialize(items, serializer)
}

pub fn as_int_array<T: Serialize + ?Sized, S: serde::Serializer>(
    items: &T,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    ArrayKind::Int.serialize(items, serializer)
}

pub fn as_long_array<T: Serialize + ?Sized, S: serde::Serializer>(
    items: &T,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    ArrayKind::Long.serialize(items, serializer)
}

impl<'de> Deserialize<'de> for ArrayKind {
    #[inline]
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_identifier(MarkerVisitor)
    }
}

struct MarkerVisitor;

impl de::Visitor<'_> for MarkerVisitor {
    type Value = ArrayKind;

    fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("the marker of an NBT array")
    }

    #[inline]
    fn visit_str<E: de::Error>(self, marker: &str) -> Result<ArrayKind, E> {
        match marker {
            BYTE_ARRAY_MARKER => Ok(ArrayKind::Byte),
            INT_ARRAY_MARKER => Ok(ArrayKind::Int),
            LONG_ARRAY_MARKER => Ok(ArrayKind::Long),
            other => Err(E::unknown_variant(
                other,
                &[BYTE_ARRAY_MARKER, INT_ARRAY_MARKER, LONG_ARRAY_MARKER],
            )),
        }
    }
}

pub trait ArrayVisitor<'de>: Sized {
    type Value;

    fn visit_array<E: de::Error>(self, kind: ArrayKind, payload: &[u8]) -> Result<Self::Value, E>;

    #[inline(always)]
    fn visit_borrowed_array<E: de::Error>(
        self,
        kind: ArrayKind,
        payload: &'de [u8],
    ) -> Result<Self::Value, E> {
        self.visit_array(kind, payload)
    }

    fn visit_other<D: serde::Deserializer<'de>>(
        self,
        deserializer: D,
    ) -> Result<Self::Value, D::Error>;
}

pub fn nbt_array<'de, D, V>(deserializer: D, visitor: V) -> Result<V::Value, D::Error>
where
    D: serde::Deserializer<'de>,
    V: ArrayVisitor<'de>,
{
    deserializer.deserialize_newtype_struct(ARRAY_MARKER, Tagged(visitor))
}

struct Tagged<V>(V);

impl<'de, V: ArrayVisitor<'de>> de::Visitor<'de> for Tagged<V> {
    type Value = V::Value;

    fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("an NBT value")
    }

    fn visit_newtype_struct<D: serde::Deserializer<'de>>(
        self,
        deserializer: D,
    ) -> Result<V::Value, D::Error> {
        self.0.visit_other(deserializer)
    }

    fn visit_enum<A: de::EnumAccess<'de>>(self, data: A) -> Result<V::Value, A::Error> {
        let (kind, payload) = data.variant()?;
        de::VariantAccess::newtype_variant_seed(
            payload,
            Payload {
                kind,
                visitor: self.0,
            },
        )
    }
}

struct Payload<V> {
    kind: ArrayKind,
    visitor: V,
}

impl<'de, V: ArrayVisitor<'de>> de::DeserializeSeed<'de> for Payload<V> {
    type Value = V::Value;

    fn deserialize<D: serde::Deserializer<'de>>(self, payload: D) -> Result<V::Value, D::Error> {
        payload.deserialize_bytes(self)
    }
}

impl<'de, V: ArrayVisitor<'de>> de::Visitor<'de> for Payload<V> {
    type Value = V::Value;

    fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("the payload of an NBT array")
    }

    fn visit_bytes<E: de::Error>(self, payload: &[u8]) -> Result<V::Value, E> {
        self.visitor.visit_array(self.kind, payload)
    }

    #[inline(always)]
    fn visit_borrowed_bytes<E: de::Error>(self, payload: &'de [u8]) -> Result<V::Value, E> {
        self.visitor.visit_borrowed_array(self.kind, payload)
    }
}
