use std::borrow::Cow;
use std::io::Write;
use std::marker::PhantomData;
use std::ops::{Deref, DerefMut};
use std::str::FromStr;
use std::{fmt, ops};

use mcrs_minecraft_codec::{ArgbInt, non_empty, optional_flag};
use mcrs_minecraft_nbt::from_tag;
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_resource_id::{Namer, Resolve, ResolveError, Resolver};
use mcrs_minecraft_wire::{Decode, Encode, Result, wire_as_named};
use serde::de::{DeserializeOwned, Visitor};
use serde::{Deserialize, Deserializer, Serialize, de};

use crate::text_types::{Naming, Resolving};
use crate::{
    ClickEvent, Color, ContentField, DataSource, HoverEvent, ItemHover, ScoreboardValueContent,
    Style, TextContent, TextMap, TextSerde, TextTypes, TranslateArg,
};

#[derive(Clone, PartialEq)]
pub struct Text<I: TextTypes = ItemHover>(Box<TextNode<I, Text<I>>>);

impl<I: TextTypes> Default for Text<I> {
    fn default() -> Self {
        Text(Box::default())
    }
}

impl<I: TextSerde> Serialize for Text<I> {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self.0.collapse_to_string() {
            Some(text) => s.serialize_str(text),
            None => self.0.serialize(s),
        }
    }
}

#[expect(
    clippy::self_named_constructors,
    reason = "Text::text is the plain-text constructor; callers write it by that name"
)]
impl<I: TextTypes> Text<I> {
    pub fn text(plain: impl Into<Cow<'static, str>>) -> Self {
        Self(Box::new(TextNode {
            content: TextContent::Text { text: plain.into() },
            ..Default::default()
        }))
    }

    pub fn translate(key: impl Into<Cow<'static, str>>, with: impl Into<Vec<Text<I>>>) -> Self {
        let with: Vec<_> = with.into().into_iter().map(TranslateArg::Text).collect();
        Self::translate_args(key, with)
    }

    pub fn translate_args(
        key: impl Into<Cow<'static, str>>,
        with: impl Into<Vec<TranslateArg<Text<I>>>>,
    ) -> Self {
        Self(Box::new(TextNode {
            content: TextContent::Translate {
                translate: key.into(),
                fallback: None,
                with: with.into(),
            },
            ..Default::default()
        }))
    }

    pub fn score(
        name: impl Into<Cow<'static, str>>,
        objective: impl Into<Cow<'static, str>>,
    ) -> Self {
        Self(Box::new(TextNode {
            content: TextContent::ScoreboardValue {
                score: ScoreboardValueContent {
                    name: name.into(),
                    objective: objective.into(),
                },
            },
            ..Default::default()
        }))
    }

    pub fn selector(selector: impl Into<Cow<'static, str>>, separator: Option<Text<I>>) -> Self {
        Self(Box::new(TextNode {
            content: TextContent::EntityNames {
                selector: selector.into(),
                separator,
            },
            ..Default::default()
        }))
    }

    pub fn keybind(keybind: impl Into<Cow<'static, str>>) -> Self {
        Self(Box::new(TextNode {
            content: TextContent::Keybind {
                keybind: keybind.into(),
            },
            ..Default::default()
        }))
    }

    pub fn nbt(
        source: DataSource,
        nbt: impl Into<Cow<'static, str>>,
        interpret: bool,
        separator: Option<Text<I>>,
    ) -> Self {
        Self(Box::new(TextNode {
            content: TextContent::Nbt {
                nbt: nbt.into(),
                interpret,
                plain: false,
                separator,
                source,
            },
            ..Default::default()
        }))
    }
}

impl<A: TextTypes> Text<A> {
    pub fn map<B: TextTypes, T: TextMap<A, B>>(&self, map: &T) -> Result<Text<B>, T::Error> {
        let extra = self
            .0
            .extra
            .iter()
            .enumerate()
            .map(|(at, text)| {
                text.map(map)
                    .map_err(|e| T::at(T::at_index(e, at), "extra"))
            })
            .collect::<Result<_, _>>()?;
        Ok(Text(Box::new(TextNode {
            content: self.0.content.map(|field, child| {
                child
                    .map(map)
                    .map_err(|error| at_content_field::<A, B, T>(error, field))
            })?,
            extra,
            style: self.0.style.map(map, |child| child.map(map))?,
        })))
    }
}

fn at_content_field<A: TextTypes, B: TextTypes, T: TextMap<A, B>>(
    error: T::Error,
    field: ContentField,
) -> T::Error {
    match field {
        ContentField::With(index) => T::at(T::at_index(error, index), "with"),
        ContentField::Separator => T::at(error, "separator"),
        ContentField::Fallback => T::at(error, "fallback"),
    }
}

impl<I: TextTypes> Deref for Text<I> {
    type Target = TextNode<I, Text<I>>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<I: TextTypes> DerefMut for Text<I> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl<I: TextTypes, T: Into<Text<I>>> ops::Add<T> for Text<I> {
    type Output = Self;

    fn add(mut self, rhs: T) -> Self::Output {
        self.extra.push(rhs.into());
        self
    }
}

impl<I: TextTypes, T: Into<Text<I>>> ops::AddAssign<T> for Text<I> {
    fn add_assign(&mut self, rhs: T) {
        self.extra.push(rhs.into());
    }
}

impl<I: TextTypes> From<Text<I>> for Cow<'_, Text<I>> {
    fn from(value: Text<I>) -> Self {
        Cow::Owned(value)
    }
}

impl<'a, I: TextTypes> From<&'a Text<I>> for Cow<'a, Text<I>> {
    fn from(value: &'a Text<I>) -> Self {
        Cow::Borrowed(value)
    }
}

impl<I: TextSerde> FromStr for Text<I> {
    type Err = serde_json::error::Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        if s.is_empty() {
            Ok(Text::default())
        } else {
            serde_json::from_str(s)
        }
    }
}

impl<I: TextSerde> From<Text<I>> for String {
    fn from(value: Text<I>) -> Self {
        format!("{value}")
    }
}

impl<I: TextTypes> fmt::Debug for Text<I> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        fmt::Debug::fmt(&self.0, f)
    }
}

impl<I: TextSerde> fmt::Display for Text<I> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let string = if f.alternate() {
            serde_json::to_string_pretty(self)
        } else {
            serde_json::to_string(self)
        }
        .map_err(|_| fmt::Error)?;

        f.write_str(&string)
    }
}

impl<'de, I: TextSerde> Deserialize<'de> for Text<I> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct TextVisitor<I>(PhantomData<I>);

        impl<'de, I: TextSerde> Visitor<'de> for TextVisitor<I> {
            type Value = Text<I>;

            fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
                write!(formatter, "a text component data type")
            }

            fn visit_str<E: de::Error>(self, v: &str) -> Result<Self::Value, E> {
                Ok(Text::text(v.to_string()))
            }

            fn visit_string<E: de::Error>(self, v: String) -> Result<Self::Value, E> {
                Ok(Text::text(v))
            }

            fn visit_seq<A: de::SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                let Some(mut res) = seq.next_element()? else {
                    return Err(de::Error::custom("List must have contents"));
                };

                while let Some(child) = seq.next_element::<Text<I>>()? {
                    res += child;
                }

                Ok(res)
            }

            fn visit_map<A: de::MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
                use de::value::MapAccessDeserializer;

                Ok(Text(Box::new(TextNode::deserialize(
                    MapAccessDeserializer::new(map),
                )?)))
            }
        }

        deserializer.deserialize_any(TextVisitor(PhantomData))
    }
}

impl<I: TextTypes> From<String> for Text<I> {
    fn from(value: String) -> Self {
        Text::text(value)
    }
}

impl<I: TextTypes> From<Cow<'static, str>> for Text<I> {
    fn from(value: Cow<'static, str>) -> Self {
        Text::text(value)
    }
}

impl<I: TextTypes> From<&'static str> for Text<I> {
    fn from(value: &'static str) -> Self {
        Text::text(value)
    }
}

impl<I> Resolve for Text<I>
where
    I: TextTypes + Resolve<Named: Clone>,
    I::Named: TextTypes<
            EntityKey = <I::EntityKey as Resolve>::Named,
            Dialog = <I::Dialog as Resolve>::Named,
        >,
    I::EntityKey: Resolve<Named: Clone>,
    I::Dialog: Resolve<Named: Clone>,
{
    type Named = Text<I::Named>;

    fn resolve<C: Resolver>(named: Text<I::Named>, ctx: &C) -> Result<Self, ResolveError> {
        named.map(&Resolving(ctx))
    }

    fn name<C: Namer>(&self, names: &C) -> Result<Text<I::Named>, ResolveError> {
        self.map(&Naming(names))
    }
}

wire_as_named!(impl<I: TextTypes> Text<I>);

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

impl<I: TextSerde> Encode for Text<I> {
    fn encode(&self, w: impl Write) -> Result<()> {
        mcrs_minecraft_nbt::encode_wire(self, w)
    }
}

impl<I: TextSerde> Decode<'_> for Text<I> {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        mcrs_minecraft_nbt::decode_wire(r)
    }
}
