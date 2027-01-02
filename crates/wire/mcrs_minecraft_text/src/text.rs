use crate::field_name;
use std::borrow::Cow;
use std::fmt;
use std::ops::{self, Deref, DerefMut};
use std::str::FromStr;

use mcrs_minecraft_codec::{ArgbInt, CutIntArray};
use mcrs_minecraft_data_value::{DataKind, DataValue, DataValueRef};
use mcrs_minecraft_nbt::{STRING_ID, StrRef, Tag};
use mcrs_minecraft_nbt_path::NbtPath;
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_resource_id::{Namer, Resolve, ResolveError, Resolver};
use mcrs_minecraft_wire::{Decode, Encode, Error, Result, Sink, wire_as_named};
use serde::de::Unexpected;
use serde::{Deserialize, Deserializer, Serialize, de};
use uuid::Uuid;

use crate::held_fields::{read, required};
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

impl<I: TextSerde> fmt::Display for Text<I> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let json = if f.alternate() {
            serde_json::to_string_pretty(self)
        } else {
            serde_json::to_string(self)
        };
        f.write_str(&json.map_err(|_| fmt::Error)?)
    }
}

impl<I: TextSerde> FromStr for Text<I> {
    type Err = serde_json::error::Error;

    fn from_str(json: &str) -> Result<Self, Self::Err> {
        if json.is_empty() {
            return Ok(Self::default());
        }
        serde_json::from_str(json)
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
    pub fn try_for_each_style<E>(
        &self,
        visit: &mut impl FnMut(&Style<I>) -> Result<(), E>,
    ) -> Result<(), E> {
        visit(&self.style)?;
        match &self.style.hover_event {
            Some(HoverEvent::ShowText { value }) => value.try_for_each_style(visit)?,
            Some(HoverEvent::ShowEntity {
                name: Some(name), ..
            }) => name.try_for_each_style(visit)?,
            Some(HoverEvent::ShowEntity { name: None, .. } | HoverEvent::ShowItem(_)) | None => {}
        }
        match &self.content {
            TextContent::Translate { with, .. } => {
                for arg in with {
                    if let TranslateArg::Text(text) = arg {
                        text.try_for_each_style(visit)?;
                    }
                }
            }
            TextContent::EntityNames {
                separator: Some(text),
                ..
            }
            | TextContent::Nbt {
                separator: Some(text),
                ..
            }
            | TextContent::Object {
                fallback: Some(text),
                ..
            } => text.try_for_each_style(visit)?,
            TextContent::Text { .. }
            | TextContent::Keybind { .. }
            | TextContent::ScoreboardValue { .. }
            | TextContent::EntityNames {
                separator: None, ..
            }
            | TextContent::Nbt {
                separator: None, ..
            }
            | TextContent::Object { fallback: None, .. } => {}
        }
        self.extra
            .iter()
            .try_for_each(|text| text.try_for_each_style(visit))
    }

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
    pub fn styled(mut self, style: Style<I>) -> Self {
        let Style {
            color,
            shadow_color,
            bold,
            italic,
            underlined,
            strikethrough,
            obfuscated,
            click_event,
            hover_event,
            insertion,
            font,
        } = style;
        let own = &mut self.style;
        own.color = color.or(own.color);
        own.shadow_color = shadow_color.or(own.shadow_color);
        own.bold = bold.or(own.bold);
        own.italic = italic.or(own.italic);
        own.underlined = underlined.or(own.underlined);
        own.strikethrough = strikethrough.or(own.strikethrough);
        own.obfuscated = obfuscated.or(own.obfuscated);
        own.click_event = click_event.or(own.click_event.take());
        own.hover_event = hover_event.or(own.hover_event.take());
        own.insertion = insertion.or(own.insertion.take());
        own.font = font.or(own.font.take());
        self
    }

    #[must_use]
    pub fn child(mut self, child: impl Into<Text<I>>) -> Self {
        self.extra.push(child.into());
        self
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

    fn add(self, rhs: T) -> Self::Output {
        self.child(rhs)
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

impl<'de, I: TextSerde> Deserialize<'de> for Text<I> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Self::from_held(DataValue::deserialize(deserializer)?.as_ref())
    }
}

impl<I: TextSerde> Text<I> {
    fn from_held<E: de::Error>(value: DataValueRef<'_>) -> Result<Self, E> {
        if let Some(text) = value.as_str() {
            return Ok(Text::text(text.into_owned()));
        }
        if let Some(mut items) = value.items() {
            let first = items
                .next()
                .ok_or_else(|| E::custom("List must have contents"))?;
            let mut text = Self::from_held(first)?;
            for child in items {
                text += Self::from_held::<E>(child)?;
            }
            return Ok(text);
        }
        if value.kind() != DataKind::Map {
            return Err(E::invalid_type(
                unexpected(value),
                &"a text component data type",
            ));
        }
        let extra = match value.get(field_name::EXTRA) {
            Some(extra) => {
                let children = extra
                    .items()
                    .filter(|children| children.len() > 0)
                    .ok_or_else(|| E::custom("'extra' is not a list with contents"))?;
                children.map(Self::from_held).collect::<Result<_, E>>()?
            }
            None => Vec::new(),
        };
        Ok(Text(Box::new(TextNode {
            content: TextContent::from_held(value)?,
            extra,
            style: Style::from_held(value)?,
        })))
    }
}

fn unexpected(value: DataValueRef<'_>) -> Unexpected<'_> {
    if let Some(integer) = value.integer() {
        Unexpected::Signed(integer)
    } else if let Some(float) = value.float() {
        Unexpected::Float(float)
    } else {
        Unexpected::Other("null or a boolean")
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

    fn name<C: Namer + Resolver>(&self, names: &C) -> Result<Text<I::Named>, ResolveError> {
        self.map(&Naming(names))
    }
}

wire_as_named!(impl<I: TextTypes> Text<I>);

impl<I: TextSerde> Encode for Text<I> {
    fn encode(&self, out: &mut impl Sink) -> Result<()> {
        mcrs_minecraft_nbt_serde::encode_wire(self, out)
    }
}

impl<I: TextSerde> Decode<'_> for Text<I> {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        if let Some((&STRING_ID, mut rest)) = r.split_first()
            && let Ok(text) = StrRef::read(&mut rest)
            && let Ok(text) = text.to_str()
        {
            *r = rest;
            return Ok(Self::text(text.into_owned()));
        }
        let value = DataValue::from(Tag::decode(r)?);
        Self::from_held::<mcrs_minecraft_nbt::Error>(value.as_ref()).map_err(Error::from)
    }
}
#[derive(Clone, PartialEq, Debug, Serialize)]
#[serde(bound(serialize = "I: TextSerde"))]
pub struct Style<I: TextTypes> {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<Color>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub shadow_color: Option<ArgbInt>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub bold: Option<bool>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub italic: Option<bool>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub underlined: Option<bool>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub strikethrough: Option<bool>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub obfuscated: Option<bool>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub click_event: Option<ClickEvent<I>>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub hover_event: Option<HoverEvent<I>>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub insertion: Option<Cow<'static, str>>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub font: Option<ResourceLocationBuf>,
}

impl<'de, I: TextSerde> Deserialize<'de> for Style<I> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = DataValue::deserialize(deserializer)?;
        if value.as_ref().kind() != DataKind::Map {
            return Err(de::Error::custom("a style is a map"));
        }
        Self::from_held(value.as_ref())
    }
}

impl<I: TextSerde> Style<I> {
    fn from_held<E: de::Error>(fields: DataValueRef<'_>) -> Result<Self, E> {
        Ok(Style {
            color: read(fields, "color")?,
            shadow_color: fields
                .get("shadow_color")
                .map(|color| ArgbInt::deserialize_cut(color.into_deserializer()))
                .transpose()
                .map_err(E::custom)?,
            bold: read(fields, "bold")?,
            italic: read(fields, "italic")?,
            underlined: read(fields, "underlined")?,
            strikethrough: read(fields, "strikethrough")?,
            obfuscated: read(fields, "obfuscated")?,
            click_event: read(fields, field_name::CLICK_EVENT)?,
            hover_event: fields
                .get(field_name::HOVER_EVENT)
                .map(HoverEvent::from_held)
                .transpose()?,
            insertion: read(fields, "insertion")?,
            font: read(fields, "font")?,
        })
    }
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
    pub fn new() -> Self {
        Self::default()
    }

    pub fn color(mut self, color: impl Into<Color>) -> Self {
        self.color = Some(color.into());
        self
    }

    pub fn bold(mut self) -> Self {
        self.bold = Some(true);
        self
    }

    pub fn italic(mut self) -> Self {
        self.italic = Some(true);
        self
    }

    pub fn underlined(mut self) -> Self {
        self.underlined = Some(true);
        self
    }

    pub fn insertion(mut self, insertion: impl Into<Cow<'static, str>>) -> Self {
        self.insertion = Some(insertion.into());
        self
    }

    pub fn click(mut self, event: ClickEvent<I>) -> Self {
        self.click_event = Some(event);
        self
    }

    pub fn hover(mut self, event: HoverEvent<I>) -> Self {
        self.hover_event = Some(event);
        self
    }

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
    pub(crate) fn map<B: TextTypes, M: TextMap<A, B>>(
        &self,
        map: &M,
    ) -> Result<Style<B>, ResolveError> {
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

    fn name<C: Namer + Resolver>(&self, names: &C) -> Result<Style<I::Named>, ResolveError> {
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

impl<I: TextSerde> TextContent<I> {
    fn from_held<E: de::Error>(fields: DataValueRef<'_>) -> Result<Self, E> {
        if let Some(kind) = fields.get(field_name::TYPE) {
            let kind = kind
                .as_str()
                .ok_or_else(|| E::custom("'type' is not a string"))?;
            return Self::of_kind(&kind, fields);
        }
        let attempt = |kind| Self::of_kind::<de::value::Error>(kind, fields).ok();
        (["text", "translatable", "keybind", "score"].into_iter())
            .find_map(attempt)
            .or_else(|| Self::selector_or_nbt(fields))
            .or_else(|| attempt("object"))
            .ok_or_else(|| E::custom("data did not match any variant of untagged enum TextContent"))
    }

    fn selector_or_nbt(fields: DataValueRef<'_>) -> Option<Self> {
        let separator = read_text::<I, de::value::Error>(fields, field_name::SEPARATOR);
        let selector = required::<_, de::value::Error>(fields, field_name::SELECTOR);
        match (selector, separator) {
            (Ok(selector), Ok(separator)) => Some(TextContent::EntityNames {
                selector,
                separator,
            }),
            (_, separator) => Self::nbt::<de::value::Error>(fields, separator.ok().flatten()).ok(),
        }
    }

    fn nbt<E: de::Error>(fields: DataValueRef<'_>, separator: Option<Text<I>>) -> Result<Self, E> {
        let nbt: Cow<'static, str> = required(fields, field_name::NBT)?;
        NbtPath::parse_text(&nbt).map_err(E::custom)?;
        let source = DataSource::from_held(fields)?;
        let interpret = lenient_flag(fields, field_name::INTERPRET);
        let plain = lenient_flag(fields, field_name::PLAIN);
        if interpret && plain {
            return Err(E::custom("'interpret' and 'plain' flags can't be both on"));
        }
        Ok(TextContent::Nbt {
            nbt,
            interpret,
            plain,
            separator,
            source,
        })
    }

    fn of_kind<E: de::Error>(kind: &str, fields: DataValueRef<'_>) -> Result<Self, E> {
        Ok(match kind {
            "text" => TextContent::Text {
                text: required(fields, field_name::TEXT)?,
            },
            "translatable" => TextContent::Translate {
                translate: required(fields, field_name::TRANSLATE)?,
                fallback: fields
                    .get(field_name::FALLBACK)
                    .and_then(DataValueRef::as_str)
                    .map(|fallback| Cow::Owned(fallback.into_owned())),
                with: match fields.get(field_name::WITH) {
                    Some(with) => with
                        .items()
                        .ok_or_else(|| E::custom("'with' is not a list"))?
                        .map(TranslateArg::from_held)
                        .collect::<Result<_, E>>()?,
                    None => Vec::new(),
                },
            },
            "keybind" => TextContent::Keybind {
                keybind: required(fields, field_name::KEYBIND)?,
            },
            "score" => TextContent::ScoreboardValue {
                score: required(fields, field_name::SCORE)?,
            },
            "selector" => TextContent::EntityNames {
                selector: required(fields, field_name::SELECTOR)?,
                separator: read_text(fields, field_name::SEPARATOR)?,
            },
            "nbt" => {
                let separator = read_text::<I, E>(fields, field_name::SEPARATOR);
                Self::nbt(fields, separator.ok().flatten())?
            }
            "object" => TextContent::Object {
                object: ObjectInfo::from_held(fields)?,
                fallback: read_text(fields, field_name::FALLBACK)?,
            },
            other => {
                return Err(E::custom(format_args!("Unknown element id: {other}")));
            }
        })
    }
}

impl<A: TextTypes> TextContent<A> {
    pub(crate) fn map<B: TextTypes, M: TextMap<A, B>>(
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
    Number(Tag),
    Text(Text<I>),
}

impl<I: TextTypes> From<i32> for TranslateArg<I> {
    fn from(value: i32) -> Self {
        TranslateArg::Number(Tag::Int(value))
    }
}

impl<I: TextTypes> From<i64> for TranslateArg<I> {
    fn from(value: i64) -> Self {
        TranslateArg::Number(Tag::Long(value))
    }
}

impl<I: TextTypes> From<f32> for TranslateArg<I> {
    fn from(value: f32) -> Self {
        TranslateArg::Number(Tag::Float(value))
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

impl<I: TextSerde> TranslateArg<I> {
    fn from_held<E: de::Error>(value: DataValueRef<'_>) -> Result<Self, E> {
        match value.kind() {
            DataKind::Bool => value.read().map(TranslateArg::Bool),
            DataKind::Number => value.read_free_nbt().map(TranslateArg::Number),
            _ => Text::from_held(value).map(TranslateArg::Text),
        }
    }
}

impl<'de, I: TextSerde> Deserialize<'de> for TranslateArg<I> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Self::from_held(DataValue::deserialize(deserializer)?.as_ref())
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
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Self::from_held(DataValue::deserialize(deserializer)?.as_ref())
    }
}

impl<I: TextSerde> HoverEvent<I> {
    fn from_held<E: de::Error>(fields: DataValueRef<'_>) -> Result<Self, E> {
        if fields.kind() != DataKind::Map {
            return Err(E::custom("a hover event is a map"));
        }
        let action: String = required(fields, field_name::ACTION)?;
        Ok(match action.as_str() {
            field_name::SHOW_TEXT => HoverEvent::ShowText {
                value: read_text(fields, field_name::VALUE)?
                    .ok_or_else(|| E::missing_field(field_name::VALUE))?,
            },
            field_name::SHOW_ITEM => HoverEvent::ShowItem(Box::new(
                I::hover_item(fields.into_deserializer()).map_err(E::custom)?,
            )),
            field_name::SHOW_ENTITY => HoverEvent::ShowEntity {
                id: required(fields, field_name::ID)?,
                uuid: read_uuid(fields)?,
                name: read_text(fields, field_name::NAME)?,
            },
            other => {
                return Err(E::unknown_variant(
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
    pub(crate) fn map<B: TextTypes, M: TextMap<A, B>>(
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

fn read_text<I: TextSerde, E: de::Error>(
    fields: DataValueRef<'_>,
    key: &str,
) -> Result<Option<Text<I>>, E> {
    fields.get(key).map(Text::from_held).transpose()
}

fn lenient_flag(fields: DataValueRef<'_>, key: &str) -> bool {
    matches!(read::<bool, de::value::Error>(fields, key), Ok(Some(true)))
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

fn read_uuid<E: de::Error>(fields: DataValueRef<'_>) -> Result<Uuid, E> {
    match fields.get(field_name::UUID).and_then(DataValueRef::as_str) {
        Some(v) => parse_hyphenated_uuid(&v)
            .ok_or_else(|| E::custom(format_args!("Invalid UUID {v}: Invalid UUID string: {v}"))),
        None => required::<CutIntArray<4>, E>(fields, field_name::UUID)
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
