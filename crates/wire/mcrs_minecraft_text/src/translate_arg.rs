use std::fmt;
use std::marker::PhantomData;

use mcrs_minecraft_nbt::tag::NbtTag;
use serde::de::DeserializeOwned;
use serde::de::{IntoDeserializer, Visitor};
use serde::{Deserialize, Deserializer, Serialize, de};

#[derive(Clone, PartialEq, Debug)]
pub enum TranslateArg<T> {
    Bool(bool),
    Number(NbtTag),
    Text(T),
}

impl<T> From<i32> for TranslateArg<T> {
    fn from(value: i32) -> Self {
        TranslateArg::Number(NbtTag::Int(value))
    }
}

impl<T> From<i64> for TranslateArg<T> {
    fn from(value: i64) -> Self {
        TranslateArg::Number(NbtTag::Long(value))
    }
}

impl<T> From<f32> for TranslateArg<T> {
    fn from(value: f32) -> Self {
        TranslateArg::Number(NbtTag::Float(value))
    }
}

impl<T: From<String>> From<String> for TranslateArg<T> {
    fn from(value: String) -> Self {
        TranslateArg::Text(T::from(value))
    }
}

impl<T: Serialize> Serialize for TranslateArg<T> {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            TranslateArg::Bool(v) => s.serialize_bool(*v),
            TranslateArg::Number(tag) => Serialize::serialize(tag, s),
            TranslateArg::Text(text) => text.serialize(s),
        }
    }
}

impl<'de, T: DeserializeOwned + From<String>> Deserialize<'de> for TranslateArg<T> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct ArgVisitor<T>(PhantomData<T>);

        fn number<'de, T, E: de::Error>(
            d: impl Deserializer<'de, Error = E>,
        ) -> Result<TranslateArg<T>, E> {
            <NbtTag as Deserialize>::deserialize(d).map(TranslateArg::Number)
        }

        impl<'de, T: DeserializeOwned + From<String>> Visitor<'de> for ArgVisitor<T> {
            type Value = TranslateArg<T>;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a number, a boolean, a string or a text component")
            }

            fn visit_bool<E: de::Error>(self, v: bool) -> Result<Self::Value, E> {
                Ok(TranslateArg::Bool(v))
            }

            fn visit_i8<E: de::Error>(self, v: i8) -> Result<Self::Value, E> {
                Ok(TranslateArg::Number(NbtTag::Byte(v)))
            }

            fn visit_i16<E: de::Error>(self, v: i16) -> Result<Self::Value, E> {
                Ok(TranslateArg::Number(NbtTag::Short(v)))
            }

            fn visit_i32<E: de::Error>(self, v: i32) -> Result<Self::Value, E> {
                Ok(TranslateArg::Number(NbtTag::Int(v)))
            }

            fn visit_i64<E: de::Error>(self, v: i64) -> Result<Self::Value, E> {
                number(v.into_deserializer())
            }

            fn visit_u64<E: de::Error>(self, v: u64) -> Result<Self::Value, E> {
                number(v.into_deserializer())
            }

            fn visit_f32<E: de::Error>(self, v: f32) -> Result<Self::Value, E> {
                Ok(TranslateArg::Number(NbtTag::Float(v)))
            }

            fn visit_f64<E: de::Error>(self, v: f64) -> Result<Self::Value, E> {
                number(v.into_deserializer())
            }

            fn visit_str<E: de::Error>(self, v: &str) -> Result<Self::Value, E> {
                Ok(TranslateArg::Text(T::from(v.to_owned())))
            }

            fn visit_seq<A: de::SeqAccess<'de>>(self, seq: A) -> Result<Self::Value, A::Error> {
                T::deserialize(de::value::SeqAccessDeserializer::new(seq)).map(TranslateArg::Text)
            }

            fn visit_map<A: de::MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
                T::deserialize(de::value::MapAccessDeserializer::new(map)).map(TranslateArg::Text)
            }
        }

        d.deserialize_any(ArgVisitor(PhantomData))
    }
}
