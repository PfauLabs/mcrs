use crate::field_name;
use std::borrow::Cow;
use std::fmt;
use std::io::Write;
use std::marker::PhantomData;
use std::ops::{self, Deref, DerefMut};
use std::str::FromStr;

use mcrs_minecraft_codec::{ArgbInt, IntArray, NonEmpty};
use mcrs_minecraft_dispatch::{Buffered, BufferedFields, BufferedView};
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_nbt_serde::optional_flag;
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_resource_id::{Namer, Resolve, ResolveError, Resolver};
use mcrs_minecraft_wire::{Decode, Encode, Result, wire_as_named};
use serde::de::{DeserializeOwned, IgnoredAny, IntoDeserializer, Unexpected, Visitor};
use serde::{Deserialize, Deserializer, Serialize, de};
use uuid::Uuid;

use crate::tagged_compound::{tagged_compound, variant};
use crate::text_types::{Naming, Resolving};
use crate::{
    ClickEvent, Color, DataSource, ItemHover, ObjectInfo, ScoreboardValueContent, TextMap,
    TextSerde, TextTypes,
};

#[derive(Clone, PartialEq, Debug)]
pub struct Text<I: TextTypes = ItemHover>(Box<TextNode<I>>);

#[derive(Clone, PartialEq, Debug, Serialize)]
#[serde(remote = "Self", bound(serialize = "I: TextSerde"))]
pub struct TextNode<I: TextTypes = ItemHover> {
    #[serde(flatten)]
    pub content: TextContent<I>,

    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub extra: Vec<Text<I>>,

    #[serde(flatten)]
    pub style: Style<I>,
}

impl<I: TextTypes> Default for TextNode<I> {
    fn default() -> Self {
        TextNode {
            content: TextContent::default(),
            extra: Vec::new(),
            style: Style::default(),
        }
    }
}

impl<I: TextTypes> Default for Text<I> {
    fn default() -> Self {
        Text(Box::default())
    }
}

impl<I: TextTypes> Deref for Text<I> {
    type Target = TextNode<I>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<I: TextTypes> DerefMut for Text<I> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl<I: TextSerde> Serialize for Text<I> {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self.collapse_to_string() {
            Some(text) => s.serialize_str(text),
            None => TextNode::serialize(&self.0, s),
        }
    }
}

#[expect(
    clippy::self_named_constructors,
    reason = "Text::text is the plain-text constructor; callers write it by that name"
)]
impl<I: TextTypes> Text<I> {
    fn with_content(content: TextContent<I>) -> Self {
        Self(Box::new(TextNode {
            content,
            ..Default::default()
        }))
    }

    pub fn text(plain: impl Into<Cow<'static, str>>) -> Self {
        Self::with_content(TextContent::Text { text: plain.into() })
    }

    pub fn translate(key: impl Into<Cow<'static, str>>, with: impl Into<Vec<Text<I>>>) -> Self {
        let with: Vec<_> = with.into().into_iter().map(TranslateArg::Text).collect();
        Self::translate_args(key, with)
    }

    pub fn translate_args(
        key: impl Into<Cow<'static, str>>,
        with: impl Into<Vec<TranslateArg<I>>>,
    ) -> Self {
        Self::with_content(TextContent::Translate {
            translate: key.into(),
            fallback: None,
            with: with.into(),
        })
    }

    pub fn score(
        name: impl Into<Cow<'static, str>>,
        objective: impl Into<Cow<'static, str>>,
    ) -> Self {
        Self::with_content(TextContent::ScoreboardValue {
            score: ScoreboardValueContent {
                name: name.into(),
                objective: objective.into(),
            },
        })
    }

    pub fn selector(selector: impl Into<Cow<'static, str>>, separator: Option<Text<I>>) -> Self {
        Self::with_content(TextContent::EntityNames {
            selector: selector.into(),
            separator,
        })
    }

    pub fn keybind(keybind: impl Into<Cow<'static, str>>) -> Self {
        Self::with_content(TextContent::Keybind {
            keybind: keybind.into(),
        })
    }

    pub fn nbt(
        source: DataSource,
        nbt: impl Into<Cow<'static, str>>,
        interpret: bool,
        separator: Option<Text<I>>,
    ) -> Self {
        Self::with_content(TextContent::Nbt {
            nbt: nbt.into(),
            interpret,
            plain: false,
            separator,
            source,
        })
    }

    #[must_use]
    pub fn collapse_to_string(&self) -> Option<&str> {
        match &self.content {
            TextContent::Text { text, .. } if self.extra.is_empty() && self.style.is_empty() => {
                Some(text)
            }
            _ => None,
        }
    }
}

impl<A: TextTypes> Text<A> {
    pub fn map<B: TextTypes, M: TextMap<A, B>>(&self, map: &M) -> Result<Text<B>, ResolveError> {
        let extra = self
            .extra
            .iter()
            .enumerate()
            .map(|(at, text)| {
                text.map(map)
                    .map_err(|e| e.at_index(at).at(field_name::EXTRA))
            })
            .collect::<Result<_, _>>()?;
        Ok(Text(Box::new(TextNode {
            content: self.content.map(map)?,
            extra,
            style: self.style.map(map)?,
        })))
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
        let human_readable = deserializer.is_human_readable();
        match deserializer.deserialize_any(TextVisitor::<I>::new(human_readable))? {
            TranslateArg::Text(text) => Ok(text),
            TranslateArg::Bool(v) => Err(de::Error::invalid_type(
                Unexpected::Bool(v),
                &TextVisitor::<I>::new(human_readable),
            )),
            TranslateArg::Number(tag) => Err(de::Error::invalid_type(
                unexpected_number(&tag),
                &TextVisitor::<I>::new(human_readable),
            )),
        }
    }
}

fn unexpected_number(tag: &NbtTag) -> Unexpected<'static> {
    match *tag {
        NbtTag::Byte(v) => Unexpected::Signed(v.into()),
        NbtTag::Short(v) => Unexpected::Signed(v.into()),
        NbtTag::Int(v) => Unexpected::Signed(v.into()),
        NbtTag::Long(v) => Unexpected::Signed(v),
        NbtTag::Float(v) => Unexpected::Float(v.into()),
        NbtTag::Double(v) => Unexpected::Float(v),
        _ => Unexpected::Other("a number"),
    }
}

fn text_flag<'de, D: Deserializer<'de>>(d: D) -> Result<Option<bool>, D::Error> {
    if d.is_human_readable() {
        Option::deserialize(d)
    } else {
        optional_flag(d)
    }
}

struct Flag(Option<bool>);

impl<'de> Deserialize<'de> for Flag {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        text_flag(d).map(Flag)
    }
}

struct TextVisitor<I> {
    human_readable: bool,
    types: PhantomData<I>,
}

impl<I> TextVisitor<I> {
    fn new(human_readable: bool) -> Self {
        TextVisitor {
            human_readable,
            types: PhantomData,
        }
    }
}

impl<'de, I: TextSerde> Visitor<'de> for TextVisitor<I> {
    type Value = TranslateArg<I>;

    fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        write!(formatter, "a text component data type")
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
        TranslateArg::number(v.into_deserializer())
    }

    fn visit_u64<E: de::Error>(self, v: u64) -> Result<Self::Value, E> {
        TranslateArg::number(v.into_deserializer())
    }

    fn visit_f32<E: de::Error>(self, v: f32) -> Result<Self::Value, E> {
        Ok(TranslateArg::Number(NbtTag::Float(v)))
    }

    fn visit_f64<E: de::Error>(self, v: f64) -> Result<Self::Value, E> {
        TranslateArg::number(v.into_deserializer())
    }

    fn visit_str<E: de::Error>(self, v: &str) -> Result<Self::Value, E> {
        Ok(TranslateArg::Text(Text::text(v.to_string())))
    }

    fn visit_string<E: de::Error>(self, v: String) -> Result<Self::Value, E> {
        Ok(TranslateArg::Text(Text::text(v)))
    }

    fn visit_seq<A: de::SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
        let Some(mut res) = seq.next_element::<Text<I>>()? else {
            return Err(de::Error::custom("List must have contents"));
        };

        while let Some(child) = seq.next_element::<Text<I>>()? {
            res += child;
        }

        Ok(TranslateArg::Text(res))
    }

    fn visit_map<A: de::MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
        let mut text = Text::default();
        let mut fields = BufferedFields::new(self.human_readable);
        let mut with = Vec::new();
        while let Some(key) = map.next_key::<String>()? {
            match key.as_str() {
                field_name::EXTRA => {
                    let extra: Option<NonEmpty<Text<I>>> = map.next_value()?;
                    text.extra = extra.map_or_else(Vec::new, |extra| extra.0);
                }
                "color" => text.style.color = map.next_value()?,
                "shadow_color" => text.style.shadow_color = map.next_value()?,
                "bold" => text.style.bold = map.next_value::<Flag>()?.0,
                "italic" => text.style.italic = map.next_value::<Flag>()?.0,
                "underlined" => text.style.underlined = map.next_value::<Flag>()?.0,
                "strikethrough" => text.style.strikethrough = map.next_value::<Flag>()?.0,
                "obfuscated" => text.style.obfuscated = map.next_value::<Flag>()?.0,
                field_name::CLICK_EVENT => text.style.click_event = map.next_value()?,
                field_name::HOVER_EVENT => text.style.hover_event = map.next_value()?,
                "insertion" => {
                    let insertion: Option<String> = map.next_value()?;
                    text.style.insertion = insertion.map(Cow::Owned);
                }
                "font" => text.style.font = map.next_value()?,
                field_name::WITH => {
                    let args: Option<Vec<TranslateArg<I>>> = map.next_value()?;
                    with = args.unwrap_or_default();
                }
                field_name::TYPE
                | field_name::TEXT
                | field_name::TRANSLATE
                | field_name::FALLBACK
                | field_name::KEYBIND
                | field_name::SCORE
                | field_name::SELECTOR
                | field_name::SEPARATOR
                | field_name::NBT
                | field_name::INTERPRET
                | field_name::PLAIN
                | field_name::SOURCE
                | field_name::ENTITY
                | field_name::BLOCK
                | field_name::STORAGE
                | field_name::OBJECT
                | field_name::ATLAS
                | field_name::SPRITE
                | field_name::PLAYER
                | field_name::HAT => {
                    let value = map.next_value()?;
                    fields.insert(key, value);
                }
                _ => {
                    map.next_value::<IgnoredAny>()?;
                }
            }
        }
        text.content = match fields.get(field_name::TYPE).map(BufferedView::value) {
            Some(Buffered::Str(kind)) => TextContent::read(kind, &fields)?,
            Some(_) => return Err(de::Error::custom("'type' is not a string")),
            None => TYPES
                .iter()
                .find_map(|kind| TextContent::read::<A::Error>(kind, &fields).ok())
                .ok_or_else(|| {
                    de::Error::custom("data did not match any variant of untagged enum TextContent")
                })?,
        };
        if let TextContent::Translate { with: args, .. } = &mut text.content {
            *args = with;
        }
        Ok(TranslateArg::Text(text))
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

impl<I: TextSerde> Encode for Text<I> {
    fn encode(&self, w: impl Write) -> Result<()> {
        mcrs_minecraft_nbt_serde::encode_wire(self, w)
    }
}

impl<I: TextSerde> Decode<'_> for Text<I> {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        mcrs_minecraft_nbt_serde::decode_wire(r)
    }
}
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(bound(serialize = "I: TextSerde", deserialize = "I: TextSerde"))]
pub struct Style<I: TextTypes> {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<Color>,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shadow_color: Option<ArgbInt>,

    #[serde(
        default,
        deserialize_with = "text_flag",
        skip_serializing_if = "Option::is_none"
    )]
    pub bold: Option<bool>,

    #[serde(
        default,
        deserialize_with = "text_flag",
        skip_serializing_if = "Option::is_none"
    )]
    pub italic: Option<bool>,

    #[serde(
        default,
        deserialize_with = "text_flag",
        skip_serializing_if = "Option::is_none"
    )]
    pub underlined: Option<bool>,

    #[serde(
        default,
        deserialize_with = "text_flag",
        skip_serializing_if = "Option::is_none"
    )]
    pub strikethrough: Option<bool>,

    #[serde(
        default,
        deserialize_with = "text_flag",
        skip_serializing_if = "Option::is_none"
    )]
    pub obfuscated: Option<bool>,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub click_event: Option<ClickEvent<I>>,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hover_event: Option<HoverEvent<I>>,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub insertion: Option<Cow<'static, str>>,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font: Option<ResourceLocationBuf>,
}

impl<I: TextTypes> Default for Style<I> {
    fn default() -> Self {
        Style {
            color: None,
            shadow_color: None,
            bold: None,
            italic: None,
            underlined: None,
            strikethrough: None,
            obfuscated: None,
            click_event: None,
            hover_event: None,
            insertion: None,
            font: None,
        }
    }
}

impl<I: TextTypes> Style<I> {
    pub fn is_empty(&self) -> bool {
        *self == Style::default()
    }

    #[must_use]
    pub fn formatting<B: TextTypes>(&self) -> Style<B> {
        Style {
            color: self.color,
            bold: self.bold,
            italic: self.italic,
            underlined: self.underlined,
            strikethrough: self.strikethrough,
            obfuscated: self.obfuscated,
            ..Style::default()
        }
    }
}

impl<A: TextTypes> Style<A> {
    pub fn map<B: TextTypes, M: TextMap<A, B>>(&self, map: &M) -> Result<Style<B>, ResolveError> {
        let click_event = self
            .click_event
            .as_ref()
            .map(|event| event.map(map).map_err(|e| e.at(field_name::CLICK_EVENT)))
            .transpose()?;
        let hover_event = self
            .hover_event
            .as_ref()
            .map(|event| event.map(map).map_err(|e| e.at(field_name::HOVER_EVENT)))
            .transpose()?;
        Ok(Style {
            color: self.color,
            shadow_color: self.shadow_color,
            bold: self.bold,
            italic: self.italic,
            underlined: self.underlined,
            strikethrough: self.strikethrough,
            obfuscated: self.obfuscated,
            click_event,
            hover_event,
            insertion: self.insertion.clone(),
            font: self.font.clone(),
        })
    }
}

impl<I> Resolve for Style<I>
where
    I: TextTypes + Resolve<Named: Clone>,
    I::Named: TextTypes<
            EntityKey = <I::EntityKey as Resolve>::Named,
            Dialog = <I::Dialog as Resolve>::Named,
        >,
    I::EntityKey: Resolve<Named: Clone>,
    I::Dialog: Resolve<Named: Clone>,
{
    type Named = Style<I::Named>;

    fn resolve<C: Resolver>(named: Style<I::Named>, ctx: &C) -> Result<Self, ResolveError> {
        named.map(&Resolving(ctx))
    }

    fn name<C: Namer>(&self, names: &C) -> Result<Style<I::Named>, ResolveError> {
        self.map(&Naming(names))
    }
}

wire_as_named!(impl<I: TextTypes> Style<I>);
#[derive(Clone, PartialEq, Debug, Serialize)]
#[serde(untagged, bound(serialize = "I: TextSerde"))]
pub enum TextContent<I: TextTypes = ItemHover> {
    Text {
        text: Cow<'static, str>,
    },
    Translate {
        translate: Cow<'static, str>,
        #[serde(skip_serializing_if = "Option::is_none")]
        fallback: Option<Cow<'static, str>>,
        #[serde(skip_serializing_if = "Vec::is_empty")]
        with: Vec<TranslateArg<I>>,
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
        separator: Option<Text<I>>,
    },
    Nbt {
        nbt: Cow<'static, str>,
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        interpret: bool,
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        plain: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        separator: Option<Text<I>>,
        #[serde(flatten)]
        source: DataSource,
    },
    Object {
        #[serde(flatten)]
        object: ObjectInfo,
        #[serde(skip_serializing_if = "Option::is_none")]
        fallback: Option<Text<I>>,
    },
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

impl<I: TextSerde> TextContent<I> {
    fn read<E: de::Error>(kind: &str, fields: &BufferedFields) -> Result<Self, E> {
        let content = match kind {
            "text" => TextContent::Text {
                text: required::<String, E>(fields, field_name::TEXT)?.into(),
            },
            "translatable" => TextContent::Translate {
                translate: required::<String, E>(fields, field_name::TRANSLATE)?.into(),
                fallback: lenient::<String>(fields, field_name::FALLBACK).map(Cow::Owned),
                with: Vec::new(),
            },
            "keybind" => TextContent::Keybind {
                keybind: required::<String, E>(fields, field_name::KEYBIND)?.into(),
            },
            "score" => TextContent::ScoreboardValue {
                score: required(fields, field_name::SCORE)?,
            },
            "selector" => TextContent::EntityNames {
                selector: required::<String, E>(fields, field_name::SELECTOR)?.into(),
                separator: read(fields, field_name::SEPARATOR)?,
            },
            "nbt" => {
                let nbt = required::<String, E>(fields, field_name::NBT)?;
                let interpret = flag(fields, field_name::INTERPRET);
                let plain = flag(fields, field_name::PLAIN);
                let separator = lenient::<Text<I>>(fields, field_name::SEPARATOR);
                let source = DataSource::deserialize(
                    subset(
                        fields,
                        &[
                            field_name::SOURCE,
                            field_name::ENTITY,
                            field_name::BLOCK,
                            field_name::STORAGE,
                        ],
                    )
                    .into_deserializer(),
                )?;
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
            "object"
                if fields.get(field_name::PLAYER).is_some()
                    && is_json_non_boolean(fields, field_name::HAT) =>
            {
                return Err(E::custom("'hat' is not a boolean"));
            }
            "object" => TextContent::Object {
                object: ObjectInfo::deserialize(
                    subset(
                        fields,
                        &[
                            field_name::OBJECT,
                            field_name::ATLAS,
                            field_name::SPRITE,
                            field_name::PLAYER,
                            field_name::HAT,
                        ],
                    )
                    .into_deserializer(),
                )?,
                fallback: read(fields, field_name::FALLBACK)?,
            },
            other => {
                return Err(E::custom(format_args!("Unknown element id: {other}")));
            }
        };
        Ok(content)
    }
}

impl<A: TextTypes> TextContent<A> {
    pub fn map<B: TextTypes, M: TextMap<A, B>>(
        &self,
        map: &M,
    ) -> Result<TextContent<B>, ResolveError> {
        let separator = |separator: &Option<Text<A>>| {
            separator
                .as_ref()
                .map(|text| text.map(map).map_err(|e| e.at(field_name::SEPARATOR)))
                .transpose()
        };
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
                        Ok::<_, ResolveError>(match arg {
                            TranslateArg::Bool(v) => TranslateArg::Bool(*v),
                            TranslateArg::Number(tag) => TranslateArg::Number(tag.clone()),
                            TranslateArg::Text(text) => TranslateArg::Text(
                                text.map(map)
                                    .map_err(|e| e.at_index(at).at(field_name::WITH))?,
                            ),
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
                separator: sep,
            } => TextContent::EntityNames {
                selector: selector.clone(),
                separator: separator(sep)?,
            },
            TextContent::Nbt {
                nbt,
                interpret,
                plain,
                separator: sep,
                source,
            } => TextContent::Nbt {
                nbt: nbt.clone(),
                interpret: *interpret,
                plain: *plain,
                separator: separator(sep)?,
                source: source.clone(),
            },
            TextContent::Object { object, fallback } => TextContent::Object {
                object: object.clone(),
                fallback: fallback
                    .as_ref()
                    .map(|text| text.map(map).map_err(|e| e.at(field_name::FALLBACK)))
                    .transpose()?,
            },
        })
    }
}

impl<I: TextTypes> Default for TextContent<I> {
    fn default() -> Self {
        Self::Text { text: "".into() }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub enum TranslateArg<I: TextTypes = ItemHover> {
    Bool(bool),
    Number(NbtTag),
    Text(Text<I>),
}

impl<I: TextTypes> From<i32> for TranslateArg<I> {
    fn from(value: i32) -> Self {
        TranslateArg::Number(NbtTag::Int(value))
    }
}

impl<I: TextTypes> From<i64> for TranslateArg<I> {
    fn from(value: i64) -> Self {
        TranslateArg::Number(NbtTag::Long(value))
    }
}

impl<I: TextTypes> From<f32> for TranslateArg<I> {
    fn from(value: f32) -> Self {
        TranslateArg::Number(NbtTag::Float(value))
    }
}

impl<I: TextTypes> From<String> for TranslateArg<I> {
    fn from(value: String) -> Self {
        TranslateArg::Text(Text::from(value))
    }
}

impl<I: TextSerde> Serialize for TranslateArg<I> {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            TranslateArg::Bool(v) => s.serialize_bool(*v),
            TranslateArg::Number(tag) => Serialize::serialize(tag, s),
            TranslateArg::Text(text) => text.serialize(s),
        }
    }
}

impl<I: TextTypes> TranslateArg<I> {
    fn number<'de, E: de::Error>(d: impl Deserializer<'de, Error = E>) -> Result<Self, E> {
        <NbtTag as Deserialize>::deserialize(d).map(TranslateArg::Number)
    }
}

impl<'de, I: TextSerde> Deserialize<'de> for TranslateArg<I> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let visitor = TextVisitor::new(d.is_human_readable());
        d.deserialize_any(visitor)
    }
}

#[derive(Clone, PartialEq, Debug, Serialize)]
#[serde(
    tag = "action",
    rename_all = "snake_case",
    bound(serialize = "I: TextSerde")
)]
pub enum HoverEvent<I: TextTypes> {
    ShowText {
        value: Text<I>,
    },
    ShowItem(Box<I>),
    ShowEntity {
        id: I::EntityKey,
        #[serde(serialize_with = "serialize_uuid")]
        uuid: Uuid,
        #[serde(skip_serializing_if = "Option::is_none")]
        name: Option<Text<I>>,
    },
}

impl<'de, I: TextSerde> Deserialize<'de> for HoverEvent<I> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let (action, fields) = tagged_compound(d, field_name::ACTION)?;
        Ok(match action.as_str() {
            field_name::SHOW_TEXT => HoverEvent::ShowText {
                value: required(&fields, field_name::VALUE)?,
            },
            field_name::SHOW_ITEM => HoverEvent::ShowItem(Box::new(variant::<D, I>(fields)?)),
            field_name::SHOW_ENTITY => HoverEvent::ShowEntity {
                id: required(&fields, field_name::ID)?,
                uuid: read_uuid(&fields)?,
                name: read(&fields, field_name::NAME)?,
            },
            other => {
                return Err(de::Error::unknown_variant(
                    other,
                    &[
                        field_name::SHOW_TEXT,
                        field_name::SHOW_ITEM,
                        field_name::SHOW_ENTITY,
                    ],
                ));
            }
        })
    }
}

impl<A: TextTypes> HoverEvent<A> {
    pub fn map<B: TextTypes, M: TextMap<A, B>>(
        &self,
        map: &M,
    ) -> Result<HoverEvent<B>, ResolveError> {
        Ok(match self {
            HoverEvent::ShowText { value } => HoverEvent::ShowText {
                value: value.map(map).map_err(|e| e.at(field_name::VALUE))?,
            },
            HoverEvent::ShowItem(item) => HoverEvent::ShowItem(Box::new(map.item(item)?)),
            HoverEvent::ShowEntity { id, uuid, name } => HoverEvent::ShowEntity {
                id: map.entity(id).map_err(|e| e.at(field_name::ID))?,
                uuid: *uuid,
                name: name
                    .as_ref()
                    .map(|name| name.map(map).map_err(|e| e.at(field_name::NAME)))
                    .transpose()?,
            },
        })
    }
}

fn required<T: DeserializeOwned, E: de::Error>(
    fields: &BufferedFields,
    key: &'static str,
) -> Result<T, E> {
    read(fields, key)?.ok_or_else(|| E::missing_field(key))
}

fn read<T: DeserializeOwned, E: de::Error>(
    fields: &BufferedFields,
    key: &str,
) -> Result<Option<T>, E> {
    fields
        .get(key)
        .map(|value| T::deserialize(value.deserializer()).map_err(E::custom))
        .transpose()
}

fn subset(fields: &BufferedFields, keys: &[&str]) -> BufferedFields {
    let mut subset = BufferedFields::new(fields.is_human_readable());
    for key in keys {
        if let Some(value) = fields.get(key) {
            subset.insert((*key).to_owned(), value.value().clone());
        }
    }
    subset
}

fn lenient<T: DeserializeOwned>(fields: &BufferedFields, key: &str) -> Option<T> {
    read::<T, de::value::Error>(fields, key).ok().flatten()
}

fn flag(fields: &BufferedFields, key: &str) -> bool {
    match fields
        .get(key)
        .map(|value| (value.value(), value.is_human_readable()))
    {
        Some((&Buffered::F32(number), false)) => number != 0.0,
        Some((&Buffered::F64(number), false)) => number != 0.0,
        _ => lenient::<Flag>(fields, key)
            .and_then(|flag| flag.0)
            .unwrap_or(false),
    }
}

fn is_json_non_boolean(fields: &BufferedFields, key: &str) -> bool {
    fields.get(key).is_some_and(|value| {
        value.is_human_readable() && !matches!(value.value(), Buffered::Bool(_))
    })
}

fn serialize_uuid<S: serde::Serializer>(uuid: &Uuid, s: S) -> Result<S::Ok, S::Error> {
    mcrs_minecraft_profile::uuid_ints(*uuid).serialize(s)
}

const HYPHENATED_LENGTH: usize = 36;

pub fn parse_hyphenated_uuid(v: &str) -> Option<Uuid> {
    Uuid::try_parse(v)
        .ok()
        .filter(|_| v.len() == HYPHENATED_LENGTH && v.matches('-').count() == 4)
}

fn read_uuid<E: de::Error>(fields: &BufferedFields) -> Result<Uuid, E> {
    match fields.get(field_name::UUID).map(BufferedView::value) {
        Some(Buffered::Str(v)) => parse_hyphenated_uuid(v)
            .ok_or_else(|| E::custom(format_args!("Invalid UUID {v}: Invalid UUID string: {v}"))),
        _ => required::<IntArray<4>, E>(fields, field_name::UUID)
            .map(mcrs_minecraft_profile::ints_uuid),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ItemHover;
    use serde_json::{Value, json};

    fn style(value: &Value) -> Result<Style<ItemHover>, serde_json::Error> {
        serde_json::from_value(value.clone())
    }

    #[test]
    fn a_chat_style_round_trips_every_key() {
        for field in [
            json!({"color": "gray"}),
            json!({"color": "#12AB34"}),
            json!({"shadow_color": -16777216}),
            json!({"bold": true}),
            json!({"italic": false}),
            json!({"underlined": true}),
            json!({"strikethrough": true}),
            json!({"obfuscated": false}),
            json!({"click_event": {"action": "run_command", "command": "/list"}}),
            json!({"hover_event": {"action": "show_text", "value": "hello"}}),
            json!({"insertion": "text"}),
            json!({"font": "minecraft:uniform"}),
            json!({}),
        ] {
            let read = style(&field).unwrap_or_else(|e| panic!("{field}: {e}"));
            assert_eq!(serde_json::to_value(&read).unwrap(), field);
        }
    }

    #[test]
    fn a_json_null_is_an_absent_key_and_no_value() {
        let read = |json: &str| serde_json::from_str::<Text<ItemHover>>(json);
        for (json, same) in [
            (r#"{"text":"a","bold":null,"extra":null}"#, r#""a""#),
            (r#"{"text":"a","junk":[null,{"b":null}]}"#, r#""a""#),
            (
                r#"{"text":null,"translate":"t","with":null}"#,
                r#"{"translate":"t"}"#,
            ),
            (
                r#"{"type":null,"text":"a","color":null,"font":null}"#,
                r#""a""#,
            ),
            (
                r#"{"text":"a","shadow_color":null,"insertion":null,"click_event":null,"hover_event":null}"#,
                r#""a""#,
            ),
            (
                r#"{"translate":"t","fallback":null,"separator":null}"#,
                r#"{"translate":"t"}"#,
            ),
            (
                r#"{"selector":"@p","separator":null}"#,
                r#"{"selector":"@p"}"#,
            ),
            (
                r#"{"nbt":"a","block":"0 0 0","source":null,"interpret":null}"#,
                r#"{"nbt":"a","block":"0 0 0"}"#,
            ),
            (
                r#"{"text":"a","click_event":{"action":"custom","id":"a:b","payload":null}}"#,
                r#"{"text":"a","click_event":{"action":"custom","id":"a:b"}}"#,
            ),
            (
                r#"{"text":"a","hover_event":{"action":"show_entity","id":"pig","uuid":[0,0,0,1],"name":null,"junk":[null]}}"#,
                r#"{"text":"a","hover_event":{"action":"show_entity","id":"pig","uuid":[0,0,0,1]}}"#,
            ),
        ] {
            let text = read(json).unwrap_or_else(|e| panic!("{json}: {e}"));
            assert_eq!(text, read(same).unwrap(), "{json}");
        }
        for json in [
            "null",
            r#"{"text":null}"#,
            r#"{"type":"text","text":null}"#,
            r#"{"text":"a","extra":[null]}"#,
            r#"{"translate":"t","with":[null]}"#,
            r#"{"text":"a","click_event":{"action":null}}"#,
            r#"{"text":"a","click_event":{"action":"open_url","url":null}}"#,
            r#"{"text":"a","click_event":{"action":"custom","id":"a:b","payload":{"c":null}}}"#,
        ] {
            assert!(read(json).is_err(), "{json}");
        }
    }
}
