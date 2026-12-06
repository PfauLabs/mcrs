use std::borrow::Cow;
use std::fmt;
use std::marker::PhantomData;

use mcrs_minecraft_core::codec::lenient;
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_nbt::from_tag;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_resource::ResourceLocationBuf;
use serde::de::{DeserializeOwned, IntoDeserializer, Visitor};
use serde::{Deserialize, Deserializer, Serialize, de};

use crate::ObjectInfo;
use crate::discriminator::{source_block, source_entity, source_storage};

#[derive(Clone, PartialEq, Debug, Serialize)]
#[serde(untagged)]
pub enum TextContent<T> {
    Text {
        text: Cow<'static, str>,
    },
    Translate {
        translate: Cow<'static, str>,
        #[serde(skip_serializing_if = "Option::is_none")]
        fallback: Option<Cow<'static, str>>,
        #[serde(skip_serializing_if = "Vec::is_empty")]
        with: Vec<TranslateArg<T>>,
    },
    Keybind {
        keybind: Cow<'static, str>,
    },
    ScoreboardValue {
        score: ScoreboardValueContent,
    },
    EntityNames {
        selector: Cow<'static, str>,
        #[serde(skip_serializing_if = "Option::is_none")]
        separator: Option<T>,
    },
    Nbt {
        nbt: Cow<'static, str>,
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        interpret: bool,
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        plain: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        separator: Option<T>,
        #[serde(flatten)]
        source: DataSource,
    },
    Object {
        #[serde(flatten)]
        object: ObjectInfo,
        #[serde(skip_serializing_if = "Option::is_none")]
        fallback: Option<T>,
    },
}

#[derive(Deserialize)]
struct TextRepr {
    text: String,
}

#[derive(Deserialize)]
#[serde(bound = "T: DeserializeOwned + From<String>")]
struct TranslateRepr<T> {
    translate: String,
    #[serde(default, deserialize_with = "lenient")]
    fallback: Option<String>,
    #[serde(default)]
    with: Vec<TranslateArg<T>>,
}

#[derive(Deserialize)]
struct KeybindRepr {
    keybind: String,
}

#[derive(Deserialize)]
struct ScoreRepr {
    score: ScoreboardValueContent,
}

#[derive(Deserialize)]
#[serde(bound = "T: DeserializeOwned + From<String>")]
struct SelectorRepr<T> {
    selector: String,
    #[serde(default)]
    separator: Option<T>,
}

#[derive(Deserialize)]
#[serde(bound = "T: DeserializeOwned + From<String>")]
struct NbtRepr<T> {
    nbt: String,
    #[serde(default, deserialize_with = "lenient")]
    interpret: bool,
    #[serde(default, deserialize_with = "lenient")]
    plain: bool,
    #[serde(default, deserialize_with = "lenient")]
    separator: Option<T>,
    #[serde(flatten)]
    source: DataSource,
}

#[derive(Deserialize)]
#[serde(bound = "T: DeserializeOwned + From<String>")]
struct ObjectRepr<T> {
    #[serde(flatten)]
    object: ObjectInfo,
    #[serde(default)]
    fallback: Option<T>,
}

const TYPES: [&str; 7] = [
    "text",
    "translatable",
    "keybind",
    "score",
    "selector",
    "nbt",
    "object",
];

impl<T: DeserializeOwned + From<String>> TextContent<T> {
    fn read<E: de::Error>(name: &str, compound: &NbtCompound) -> Result<Self, E> {
        let tag = || NbtTag::Compound(compound.clone());
        let content = match name {
            "text" => {
                let TextRepr { text } = from_tag(tag()).map_err(E::custom)?;
                TextContent::Text { text: text.into() }
            }
            "translatable" => {
                let TranslateRepr::<T> {
                    translate,
                    fallback,
                    with,
                } = from_tag(tag()).map_err(E::custom)?;
                TextContent::Translate {
                    translate: translate.into(),
                    fallback: fallback.map(Cow::Owned),
                    with,
                }
            }
            "keybind" => {
                let KeybindRepr { keybind } = from_tag(tag()).map_err(E::custom)?;
                TextContent::Keybind {
                    keybind: keybind.into(),
                }
            }
            "score" => {
                let ScoreRepr { score } = from_tag(tag()).map_err(E::custom)?;
                TextContent::ScoreboardValue { score }
            }
            "selector" => {
                let SelectorRepr::<T> {
                    selector,
                    separator,
                } = from_tag(tag()).map_err(E::custom)?;
                TextContent::EntityNames {
                    selector: selector.into(),
                    separator,
                }
            }
            "nbt" => {
                let NbtRepr::<T> {
                    nbt,
                    interpret,
                    plain,
                    separator,
                    source,
                } = from_tag(tag()).map_err(E::custom)?;
                if interpret && plain {
                    return Err(E::custom("'interpret' and 'plain' flags can't be both on"));
                }
                TextContent::Nbt {
                    nbt: nbt.into(),
                    interpret,
                    plain,
                    separator,
                    source,
                }
            }
            "object" => {
                let ObjectRepr::<T> { object, fallback } = from_tag(tag()).map_err(E::custom)?;
                TextContent::Object { object, fallback }
            }
            other => {
                return Err(E::custom(format_args!("Unknown element id: {other}")));
            }
        };
        Ok(content)
    }
}

impl<'de, T: DeserializeOwned + From<String>> Deserialize<'de> for TextContent<T> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let compound = NbtCompound::deserialize(d)?;
        match compound.get("type") {
            Some(NbtTag::String(name)) => Self::read(name, &compound),
            Some(_) => Err(de::Error::custom("'type' is not a string")),
            None => TYPES
                .iter()
                .find_map(|name| Self::read::<D::Error>(name, &compound).ok())
                .ok_or_else(|| {
                    de::Error::custom("data did not match any variant of untagged enum TextContent")
                }),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ContentField {
    With(usize),
    Separator,
    Fallback,
}

impl<T> TextContent<T> {
    pub fn map<U, E>(
        &self,
        mut map: impl FnMut(ContentField, &T) -> Result<U, E>,
    ) -> Result<TextContent<U>, E> {
        Ok(match self {
            TextContent::Text { text } => TextContent::Text { text: text.clone() },
            TextContent::Translate {
                translate,
                fallback,
                with,
            } => TextContent::Translate {
                translate: translate.clone(),
                fallback: fallback.clone(),
                with: with
                    .iter()
                    .enumerate()
                    .map(|(at, arg)| {
                        Ok(match arg {
                            TranslateArg::Bool(v) => TranslateArg::Bool(*v),
                            TranslateArg::Number(tag) => TranslateArg::Number(tag.clone()),
                            TranslateArg::Text(text) => {
                                TranslateArg::Text(map(ContentField::With(at), text)?)
                            }
                        })
                    })
                    .collect::<Result<_, _>>()?,
            },
            TextContent::Keybind { keybind } => TextContent::Keybind {
                keybind: keybind.clone(),
            },
            TextContent::ScoreboardValue { score } => TextContent::ScoreboardValue {
                score: score.clone(),
            },
            TextContent::EntityNames {
                selector,
                separator,
            } => TextContent::EntityNames {
                selector: selector.clone(),
                separator: separator
                    .as_ref()
                    .map(|text| map(ContentField::Separator, text))
                    .transpose()?,
            },
            TextContent::Nbt {
                nbt,
                interpret,
                plain,
                separator,
                source,
            } => TextContent::Nbt {
                nbt: nbt.clone(),
                interpret: *interpret,
                plain: *plain,
                separator: separator
                    .as_ref()
                    .map(|text| map(ContentField::Separator, text))
                    .transpose()?,
                source: source.clone(),
            },
            TextContent::Object { object, fallback } => TextContent::Object {
                object: object.clone(),
                fallback: fallback
                    .as_ref()
                    .map(|text| map(ContentField::Fallback, text))
                    .transpose()?,
            },
        })
    }
}

impl<T> Default for TextContent<T> {
    fn default() -> Self {
        Self::Text { text: "".into() }
    }
}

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

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub enum DataSource {
    Entity {
        #[serde(
            rename = "source",
            default,
            deserialize_with = "source_entity",
            skip_serializing
        )]
        typed: (),
        entity: Cow<'static, str>,
    },
    Block {
        #[serde(
            rename = "source",
            default,
            deserialize_with = "source_block",
            skip_serializing
        )]
        typed: (),
        block: Cow<'static, str>,
    },
    Storage {
        #[serde(
            rename = "source",
            default,
            deserialize_with = "source_storage",
            skip_serializing
        )]
        typed: (),
        storage: ResourceLocationBuf,
    },
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct ScoreboardValueContent {
    pub name: Cow<'static, str>,
    pub objective: Cow<'static, str>,
}
