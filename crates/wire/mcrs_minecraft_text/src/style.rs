use mcrs_minecraft_resource::{Namer, Resolve, ResolveError, Resolver, ResourceLocationBuf};
use mcrs_minecraft_wire::wire_as_named;
use std::borrow::Cow;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::text_types::{Naming, Resolving};
use crate::{
    ClickEvent, Color, DeclaredStyle, GlyphFont, HoverEvent, TextMap, TextSerde, TextTypes,
};
use mcrs_minecraft_core::codec::{ArgbInt, optional_flag};

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(
    deny_unknown_fields,
    bound(
        serialize = "I: TextSerde, T: Serialize",
        deserialize = "I: TextSerde, T: DeserializeOwned"
    )
)]
pub struct Style<I: TextTypes, T> {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<Color>,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shadow_color: Option<ArgbInt>,

    #[serde(
        default,
        deserialize_with = "optional_flag",
        skip_serializing_if = "Option::is_none"
    )]
    pub bold: Option<bool>,

    #[serde(
        default,
        deserialize_with = "optional_flag",
        skip_serializing_if = "Option::is_none"
    )]
    pub italic: Option<bool>,

    #[serde(
        default,
        deserialize_with = "optional_flag",
        skip_serializing_if = "Option::is_none"
    )]
    pub underlined: Option<bool>,

    #[serde(
        default,
        deserialize_with = "optional_flag",
        skip_serializing_if = "Option::is_none"
    )]
    pub strikethrough: Option<bool>,

    #[serde(
        default,
        deserialize_with = "optional_flag",
        skip_serializing_if = "Option::is_none"
    )]
    pub obfuscated: Option<bool>,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub click_event: Option<ClickEvent<I>>,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hover_event: Option<HoverEvent<I, T>>,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub insertion: Option<Cow<'static, str>>,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font: Option<ResourceLocationBuf>,
}

impl<I: TextTypes, T> Default for Style<I, T> {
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

impl<I: TextTypes, T> Style<I, T> {
    pub fn is_empty(&self) -> bool
    where
        T: PartialEq,
    {
        *self == Style::default()
    }

    #[must_use]
    pub fn declared(&self) -> DeclaredStyle {
        DeclaredStyle {
            click_event: self.click_event.is_some(),
            hover_event: self.hover_event.is_some(),
            font: self.font.is_some(),
            strikethrough_enabled: self.strikethrough == Some(true),
            underlined_enabled: self.underlined == Some(true),
        }
    }

    #[must_use]
    pub fn formatting<B: TextTypes, U>(&self) -> Style<B, U> {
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

    #[must_use]
    pub fn resolve<'a>(&'a self, parent: ResolvedStyle<'a, I, T>) -> ResolvedStyle<'a, I, T> {
        ResolvedStyle {
            color: self.color.or(parent.color),
            shadow_color: self.shadow_color.or(parent.shadow_color),
            obfuscated: self.obfuscated.unwrap_or(parent.obfuscated),
            bold: self.bold.unwrap_or(parent.bold),
            strikethrough: self.strikethrough.unwrap_or(parent.strikethrough),
            underlined: self.underlined.unwrap_or(parent.underlined),
            italic: self.italic.unwrap_or(parent.italic),
            click_event: self.click_event.as_ref().or(parent.click_event),
            hover_event: self.hover_event.as_ref().or(parent.hover_event),
            insertion: self.insertion.as_deref().or(parent.insertion),
            font: self.font.as_ref().map(GlyphFont::Named).or(parent.font),
        }
    }
}

#[derive(Debug, PartialEq)]
#[non_exhaustive]
pub struct ResolvedStyle<'a, I: TextTypes, T> {
    pub color: Option<Color>,
    pub shadow_color: Option<ArgbInt>,
    pub obfuscated: bool,
    pub bold: bool,
    pub strikethrough: bool,
    pub underlined: bool,
    pub italic: bool,
    pub click_event: Option<&'a ClickEvent<I>>,
    pub hover_event: Option<&'a HoverEvent<I, T>>,
    pub insertion: Option<&'a str>,
    pub font: Option<GlyphFont<'a>>,
}

impl<I: TextTypes, T> Clone for ResolvedStyle<'_, I, T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<I: TextTypes, T> Copy for ResolvedStyle<'_, I, T> {}

impl<I: TextTypes, T> Default for ResolvedStyle<'_, I, T> {
    fn default() -> Self {
        Self {
            color: None,
            shadow_color: None,
            obfuscated: false,
            bold: false,
            strikethrough: false,
            underlined: false,
            italic: false,
            click_event: None,
            hover_event: None,
            insertion: None,
            font: None,
        }
    }
}

impl<A: TextTypes, T> Style<A, T> {
    pub fn map<B: TextTypes, U, M: TextMap<A, B>>(
        &self,
        map: &M,
        child: impl FnMut(&T) -> Result<U, M::Error>,
    ) -> Result<Style<B, U>, M::Error> {
        let click_event = self
            .click_event
            .as_ref()
            .map(|event| event.map(map).map_err(|e| M::at(e, "click_event")))
            .transpose()?;
        let hover_event = self
            .hover_event
            .as_ref()
            .map(|event| event.map(map, child).map_err(|e| M::at(e, "hover_event")))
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

impl<I, T> Resolve for Style<I, T>
where
    I: TextTypes + Resolve<Named: Clone>,
    I::Named: TextTypes<
            EntityKey = <I::EntityKey as Resolve>::Named,
            Dialog = <I::Dialog as Resolve>::Named,
        >,
    I::EntityKey: Resolve<Named: Clone>,
    I::Dialog: Resolve<Named: Clone>,
    T: Resolve<Named: Clone>,
{
    type Named = Style<I::Named, T::Named>;

    fn resolve<C: Resolver>(
        named: Style<I::Named, T::Named>,
        ctx: &C,
    ) -> Result<Self, ResolveError> {
        named.map(&Resolving(ctx), |child| T::resolve(child.clone(), ctx))
    }

    fn name<C: Namer>(&self, names: &C) -> Result<Style<I::Named, T::Named>, ResolveError> {
        self.map(&Naming(names), |child| child.name(names))
    }
}

wire_as_named!(impl<I: TextTypes, T> Style<I, T>);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ItemHover, Text};
    use serde_json::{Value, json};

    fn style(value: &Value) -> Result<Style<ItemHover, Text>, serde_json::Error> {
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
}
