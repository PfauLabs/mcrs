use mcrs_minecraft_resource::ResourceLocationBuf;
use std::borrow::Cow;
use std::fmt;
use std::marker::PhantomData;

use mcrs_minecraft_core::codec::non_empty;
use mcrs_minecraft_nbt::compound::NbtCompound;
use mcrs_minecraft_nbt::from_tag;
use mcrs_minecraft_nbt::tag::NbtTag;
use serde::de::{DeserializeOwned, Visitor};
use serde::{Deserialize, Deserializer, Serialize, de};

use crate::{
    ClickEvent, Color, HoverEvent, Style, TextContent, TextSerde, TextTypes, TranslateArg,
};
use mcrs_minecraft_core::codec::{ArgbInt, optional_flag};

#[derive(Clone, PartialEq, Debug, Serialize)]
#[serde(bound(serialize = "I: TextSerde, T: Serialize"))]
pub struct TextNode<I: TextTypes, T> {
    #[serde(flatten)]
    pub content: TextContent<T>,

    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub extra: Vec<T>,

    #[serde(flatten)]
    pub style: Style<I, T>,
}

impl<I: TextTypes, T> Default for TextNode<I, T> {
    fn default() -> Self {
        TextNode {
            content: TextContent::default(),
            extra: Vec::new(),
            style: Style::default(),
        }
    }
}

impl<'de, I: TextSerde, T: DeserializeOwned + From<String>> Deserialize<'de> for TextNode<I, T> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct Flag(Option<bool>);

        impl<'de> Deserialize<'de> for Flag {
            fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                optional_flag(d).map(Flag)
            }
        }

        struct Siblings<T>(Vec<T>);

        impl<'de, T: DeserializeOwned> Deserialize<'de> for Siblings<T> {
            fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                non_empty(d).map(Siblings)
            }
        }

        struct InnerVisitor<I, T>(PhantomData<(I, T)>);

        impl<'de, I: TextSerde, T: DeserializeOwned + From<String>> Visitor<'de> for InnerVisitor<I, T> {
            type Value = TextNode<I, T>;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a text component")
            }

            fn visit_map<A: de::MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut inner = TextNode::default();
                let mut content = NbtCompound::new();
                let mut with: Option<Vec<TranslateArg<T>>> = None;
                macro_rules! style {
                    ($($field:ident).+, $ty:ty, $get:expr) => {{
                        let value: $ty = map.next_value()?;
                        inner.$($field).+ = $get(value);
                    }};
                }
                while let Some(key) = map.next_key::<String>()? {
                    match key.as_str() {
                        "extra" => style!(extra, Siblings<T>, |v: Siblings<T>| v.0),
                        "color" => style!(style.color, Color, Some),
                        "shadow_color" => style!(style.shadow_color, ArgbInt, Some),
                        "bold" => style!(style.bold, Flag, |v: Flag| v.0),
                        "italic" => style!(style.italic, Flag, |v: Flag| v.0),
                        "underlined" => style!(style.underlined, Flag, |v: Flag| v.0),
                        "strikethrough" => {
                            style!(style.strikethrough, Flag, |v: Flag| v.0);
                        }
                        "obfuscated" => style!(style.obfuscated, Flag, |v: Flag| v.0),
                        "click_event" => style!(style.click_event, ClickEvent<I>, Some),
                        "hover_event" => style!(style.hover_event, HoverEvent<I, T>, Some),
                        "insertion" => {
                            style!(style.insertion, String, |v: String| Some(Cow::Owned(v)));
                        }
                        "font" => style!(style.font, ResourceLocationBuf, Some),
                        "with" => with = Some(map.next_value()?),
                        _ => content.child_tags.push((key, map.next_value::<NbtTag>()?)),
                    }
                }
                inner.content = from_tag(NbtTag::Compound(content)).map_err(de::Error::custom)?;
                if let (TextContent::Translate { with: args, .. }, Some(with)) =
                    (&mut inner.content, with)
                {
                    *args = with;
                }
                Ok(inner)
            }
        }

        d.deserialize_map(InnerVisitor(PhantomData))
    }
}

impl<I: TextTypes, T: PartialEq> TextNode<I, T> {
    pub(crate) fn collapse_to_string(&self) -> Option<&str> {
        match &self.content {
            TextContent::Text { text, .. } if self.extra.is_empty() && self.style.is_empty() => {
                Some(text)
            }
            _ => None,
        }
    }
}
