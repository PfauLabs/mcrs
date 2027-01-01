use alloc::string::String;
use alloc::vec::Vec;
use core::fmt;

use serde::{Deserialize, Serialize};

use crate::encoded_tag::EncodedTag;
use crate::kind::Kind;
use crate::number::{positive_zero_f32, positive_zero_f64};
use crate::tag::{Compound, CompoundRef, ListRef, Tag, TagRef};

pub const NBT_ARRAY_TAG: &str = "__nbt_array";
pub const NBT_INT_ARRAY_TAG: &str = "__nbt_int_array";
pub const NBT_LONG_ARRAY_TAG: &str = "__nbt_long_array";
pub const NBT_BYTE_ARRAY_TAG: &str = "__nbt_byte_array";
pub const NBT_COMPOUND_TAG: &str = "__nbt_compound";

impl Serialize for Tag {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.view().serialize(serializer)
    }
}

impl Serialize for TagRef<'_> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let plain_lists = serializer.is_human_readable();
        match self {
            Self::Byte(v) => serializer.serialize_i8(*v),
            Self::Short(v) => serializer.serialize_i16(*v),
            Self::Int(v) => serializer.serialize_i32(*v),
            Self::Long(v) => serializer.serialize_i64(*v),
            Self::Float(v) => serializer.serialize_f32(positive_zero_f32(*v)),
            Self::Double(v) => serializer.serialize_f64(positive_zero_f64(*v)),
            Self::ByteArray(v) if plain_lists => serializer.collect_seq(v.iter().map(|b| *b as i8)),
            Self::ByteArray(v) => {
                serializer.serialize_newtype_variant(NBT_ARRAY_TAG, 0, NBT_BYTE_ARRAY_TAG, v)
            }
            Self::String(v) => serializer.serialize_str(&v.as_str()),
            Self::List(v) => v.serialize(serializer),
            Self::Compound(v) => v.serialize(serializer),
            Self::IntArray(v) if plain_lists => serializer.collect_seq(v.iter()),
            Self::IntArray(v) => {
                serializer.serialize_newtype_variant(NBT_ARRAY_TAG, 0, NBT_INT_ARRAY_TAG, v)
            }
            Self::LongArray(v) if plain_lists => serializer.collect_seq(v.iter()),
            Self::LongArray(v) => {
                serializer.serialize_newtype_variant(NBT_ARRAY_TAG, 0, NBT_LONG_ARRAY_TAG, v)
            }
        }
    }
}

impl Serialize for ListRef<'_> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(self.iter())
    }
}

impl Serialize for Compound {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.view().serialize(serializer)
    }
}

impl Serialize for CompoundRef<'_> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeMap;
        let mut map = serializer.serialize_map(Some(self.len()))?;
        for (key, value) in self.iter() {
            map.serialize_entry(&*key.as_str(), &value)?;
        }
        map.end()
    }
}

impl<'de> Deserialize<'de> for Tag {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct TagVisitor;

        impl<'de> serde::de::Visitor<'de> for TagVisitor {
            type Value = Tag;

            fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
                formatter.write_str("an NBT tag")
            }

            fn visit_bool<E>(self, v: bool) -> Result<Self::Value, E> {
                Ok(Tag::Byte(i8::from(v)))
            }

            fn visit_i8<E>(self, v: i8) -> Result<Self::Value, E> {
                Ok(Tag::Byte(v))
            }

            fn visit_i16<E>(self, v: i16) -> Result<Self::Value, E> {
                Ok(Tag::Short(v))
            }

            fn visit_i32<E>(self, v: i32) -> Result<Self::Value, E> {
                Ok(Tag::Int(v))
            }

            fn visit_i64<E>(self, v: i64) -> Result<Self::Value, E> {
                Ok(Tag::Long(v))
            }

            fn visit_u64<E>(self, v: u64) -> Result<Self::Value, E> {
                Ok(i64::try_from(v).map_or_else(|_| Tag::double(v as f64), Tag::Long))
            }

            fn visit_f32<E>(self, v: f32) -> Result<Self::Value, E> {
                Ok(Tag::float(v))
            }

            fn visit_f64<E>(self, v: f64) -> Result<Self::Value, E> {
                Ok(Tag::double(v))
            }

            fn visit_str<E: serde::de::Error>(self, v: &str) -> Result<Self::Value, E> {
                Ok(Tag::from(v))
            }

            fn visit_seq<A: serde::de::SeqAccess<'de>>(
                self,
                seq: A,
            ) -> Result<Self::Value, A::Error> {
                let items = serde::de::value::SeqAccessDeserializer::new(seq);
                Ok(Tag::from(Vec::<Tag>::deserialize(items)?))
            }

            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                map: A,
            ) -> Result<Self::Value, A::Error> {
                Ok(Tag::Compound(Compound::deserialize(
                    serde::de::value::MapAccessDeserializer::new(map),
                )?))
            }

            fn visit_newtype_struct<D: serde::Deserializer<'de>>(
                self,
                deserializer: D,
            ) -> Result<Self::Value, D::Error> {
                deserializer.deserialize_any(self)
            }

            fn visit_enum<A: serde::de::EnumAccess<'de>>(
                self,
                data: A,
            ) -> Result<Self::Value, A::Error> {
                use serde::de::VariantAccess;
                let (variant, access): (String, _) = data.variant()?;
                match variant.as_str() {
                    NBT_BYTE_ARRAY_TAG => Ok(Tag::ByteArray(
                        access.newtype_variant::<Vec<u8>>()?.into_boxed_slice(),
                    )),
                    NBT_INT_ARRAY_TAG => Ok(Tag::from(access.newtype_variant::<Vec<i32>>()?)),
                    NBT_LONG_ARRAY_TAG => Ok(Tag::from(access.newtype_variant::<Vec<i64>>()?)),
                    other => Err(serde::de::Error::unknown_variant(
                        other,
                        &[NBT_BYTE_ARRAY_TAG, NBT_INT_ARRAY_TAG, NBT_LONG_ARRAY_TAG],
                    )),
                }
            }
        }

        deserializer.deserialize_newtype_struct(NBT_ARRAY_TAG, TagVisitor)
    }
}

impl<'de> Deserialize<'de> for Compound {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct CompoundVisitor;

        impl<'de> serde::de::Visitor<'de> for CompoundVisitor {
            type Value = Compound;

            fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
                formatter.write_str("an NBT compound")
            }

            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                mut map: A,
            ) -> Result<Self::Value, A::Error> {
                let mut nodes = Vec::new();
                while let Some((key, tag)) = map.next_entry::<String, _>()? {
                    nodes.push((key, tag));
                }
                Ok(nodes.into_iter().collect())
            }

            fn visit_bytes<E: serde::de::Error>(self, payload: &[u8]) -> Result<Self::Value, E> {
                match Tag::from_encoded(EncodedTag::from_parts(Kind::Compound, payload)) {
                    Ok(Tag::Compound(compound)) => Ok(compound),
                    _ => Err(E::custom("the bytes are not an NBT compound")),
                }
            }

            fn visit_newtype_struct<D: serde::Deserializer<'de>>(
                self,
                deserializer: D,
            ) -> Result<Self::Value, D::Error> {
                deserializer.deserialize_map(self)
            }
        }

        deserializer.deserialize_newtype_struct(NBT_COMPOUND_TAG, CompoundVisitor)
    }
}
