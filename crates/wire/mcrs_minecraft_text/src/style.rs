use std::borrow::Cow;
use std::cmp::Ordering;
use std::fmt;
use std::hash::Hash;

use mcrs_minecraft_codec::ArgbInt;
use mcrs_minecraft_nbt_serde::optional_flag;
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_resource_id::{Namer, Resolve, ResolveError, Resolver};
use mcrs_minecraft_wire::wire_as_named;
use serde::de::{DeserializeOwned, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use thiserror::Error;

use crate::text_types::{Naming, Resolving};
use crate::{ClickEvent, HoverEvent, ObjectInfo, TextMap, TextSerde, TextTypes};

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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct DeclaredStyle {
    pub click_event: bool,
    pub hover_event: bool,
    pub font: bool,
    pub strikethrough_enabled: bool,
    pub underlined_enabled: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GlyphFont<'a> {
    Named(&'a ResourceLocationBuf),
    Object(&'a ObjectInfo),
}

#[derive(Debug, Eq, Clone, Copy)]
pub enum Color {
    Rgb(RgbColor),
    Named(NamedColor),
}

#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct RgbColor {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum NamedColor {
    Black = 0,
    DarkBlue,
    DarkGreen,
    DarkAqua,
    DarkRed,
    DarkPurple,
    Gold,
    Gray,
    DarkGray,
    Blue,
    Green,
    Aqua,
    Red,
    LightPurple,
    Yellow,
    White,
}

#[derive(Debug, Error, PartialEq, PartialOrd, Clone, Copy, Hash, Eq, Ord)]
#[error("invalid color name or hex code")]
pub struct ColorError;

impl Color {
    pub const AQUA: Self = Self::Named(NamedColor::Aqua);
    pub const BLACK: Self = Self::Named(NamedColor::Black);
    pub const BLUE: Self = Self::Named(NamedColor::Blue);
    pub const DARK_AQUA: Self = Self::Named(NamedColor::DarkAqua);
    pub const DARK_BLUE: Self = Self::Named(NamedColor::DarkBlue);
    pub const DARK_GRAY: Self = Self::Named(NamedColor::DarkGray);
    pub const DARK_GREEN: Self = Self::Named(NamedColor::DarkGreen);
    pub const DARK_PURPLE: Self = Self::Named(NamedColor::DarkPurple);
    pub const DARK_RED: Self = Self::Named(NamedColor::DarkRed);
    pub const GOLD: Self = Self::Named(NamedColor::Gold);
    pub const GRAY: Self = Self::Named(NamedColor::Gray);
    pub const GREEN: Self = Self::Named(NamedColor::Green);
    pub const LIGHT_PURPLE: Self = Self::Named(NamedColor::LightPurple);
    pub const RED: Self = Self::Named(NamedColor::Red);
    pub const WHITE: Self = Self::Named(NamedColor::White);
    pub const YELLOW: Self = Self::Named(NamedColor::Yellow);

    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self::Rgb(RgbColor::new(r, g, b))
    }
}

impl RgbColor {
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }
    pub fn to_named_lossy(self) -> NamedColor {
        fn squared_distance(c1: RgbColor, c2: RgbColor) -> i32 {
            (i32::from(c1.r) - i32::from(c2.r)).pow(2)
                + (i32::from(c1.g) - i32::from(c2.g)).pow(2)
                + (i32::from(c1.b) - i32::from(c2.b)).pow(2)
        }

        [
            NamedColor::Aqua,
            NamedColor::Black,
            NamedColor::Blue,
            NamedColor::DarkAqua,
            NamedColor::DarkBlue,
            NamedColor::DarkGray,
            NamedColor::DarkGreen,
            NamedColor::DarkPurple,
            NamedColor::DarkRed,
            NamedColor::Gold,
            NamedColor::Gray,
            NamedColor::Green,
            NamedColor::LightPurple,
            NamedColor::Red,
            NamedColor::White,
            NamedColor::Yellow,
        ]
        .into_iter()
        .fold((NamedColor::White, i32::MAX), |closest, named| {
            let distance = squared_distance(named.into(), self);
            if distance < closest.1 {
                (named, distance)
            } else {
                closest
            }
        })
        .0
    }
}

impl NamedColor {
    pub const fn from_hex_digit(digit: char) -> Option<Self> {
        Some(match digit.to_ascii_lowercase() {
            '0' => Self::Black,
            '1' => Self::DarkBlue,
            '2' => Self::DarkGreen,
            '3' => Self::DarkAqua,
            '4' => Self::DarkRed,
            '5' => Self::DarkPurple,
            '6' => Self::Gold,
            '7' => Self::Gray,
            '8' => Self::DarkGray,
            '9' => Self::Blue,
            'a' => Self::Green,
            'b' => Self::Aqua,
            'c' => Self::Red,
            'd' => Self::LightPurple,
            'e' => Self::Yellow,
            'f' => Self::White,
            _ => return None,
        })
    }
    pub const fn hex_digit(self) -> char {
        self.code().0
    }
    pub const fn name(self) -> &'static str {
        self.code().1
    }

    const fn code(self) -> (char, &'static str) {
        match self {
            Self::Black => ('0', "black"),
            Self::DarkBlue => ('1', "dark_blue"),
            Self::DarkGreen => ('2', "dark_green"),
            Self::DarkAqua => ('3', "dark_aqua"),
            Self::DarkRed => ('4', "dark_red"),
            Self::DarkPurple => ('5', "dark_purple"),
            Self::Gold => ('6', "gold"),
            Self::Gray => ('7', "gray"),
            Self::DarkGray => ('8', "dark_gray"),
            Self::Blue => ('9', "blue"),
            Self::Green => ('a', "green"),
            Self::Aqua => ('b', "aqua"),
            Self::Red => ('c', "red"),
            Self::LightPurple => ('d', "light_purple"),
            Self::Yellow => ('e', "yellow"),
            Self::White => ('f', "white"),
        }
    }
}

impl PartialEq for Color {
    fn eq(&self, other: &Self) -> bool {
        match (*self, *other) {
            (Self::Rgb(rgb1), Self::Rgb(rgb2)) => rgb1 == rgb2,
            (Self::Named(normal1), Self::Named(normal2)) => normal1 == normal2,
            (Self::Rgb(rgb), Self::Named(normal)) | (Self::Named(normal), Self::Rgb(rgb)) => {
                rgb == RgbColor::from(normal)
            }
        }
    }
}

impl PartialOrd for Color {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Color {
    fn cmp(&self, other: &Self) -> Ordering {
        let rgb = |color: &Self| match color {
            Self::Rgb(rgb) => *rgb,
            Self::Named(named) => RgbColor::from(*named),
        };
        rgb(self).cmp(&rgb(other))
    }
}

impl Hash for Color {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        match self {
            Self::Rgb(rgb) => rgb.hash(state),
            Self::Named(normal) => RgbColor::from(*normal).hash(state),
        }
    }
}

impl From<NamedColor> for RgbColor {
    fn from(value: NamedColor) -> Self {
        match value {
            NamedColor::Aqua => Self::new(85, 255, 255),
            NamedColor::Black => Self::new(0, 0, 0),
            NamedColor::Blue => Self::new(85, 85, 255),
            NamedColor::DarkAqua => Self::new(0, 170, 170),
            NamedColor::DarkBlue => Self::new(0, 0, 170),
            NamedColor::DarkGray => Self::new(85, 85, 85),
            NamedColor::DarkGreen => Self::new(0, 170, 0),
            NamedColor::DarkPurple => Self::new(170, 0, 170),
            NamedColor::DarkRed => Self::new(170, 0, 0),
            NamedColor::Gold => Self::new(255, 170, 0),
            NamedColor::Gray => Self::new(170, 170, 170),
            NamedColor::Green => Self::new(85, 255, 85),
            NamedColor::LightPurple => Self::new(255, 85, 255),
            NamedColor::Red => Self::new(255, 85, 85),
            NamedColor::White => Self::new(255, 255, 255),
            NamedColor::Yellow => Self::new(255, 255, 85),
        }
    }
}

impl From<RgbColor> for Color {
    fn from(value: RgbColor) -> Self {
        Self::Rgb(value)
    }
}

impl From<NamedColor> for Color {
    fn from(value: NamedColor) -> Self {
        Self::Named(value)
    }
}

impl TryFrom<&str> for Color {
    type Error = ColorError;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        if value.starts_with('#') {
            return Ok(Self::Rgb(RgbColor::try_from(value)?));
        }

        Ok(Self::Named(NamedColor::try_from(value)?))
    }
}

impl TryFrom<&str> for NamedColor {
    type Error = ColorError;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        match value {
            "black" => Ok(NamedColor::Black),
            "dark_blue" => Ok(NamedColor::DarkBlue),
            "dark_green" => Ok(NamedColor::DarkGreen),
            "dark_aqua" => Ok(NamedColor::DarkAqua),
            "dark_red" => Ok(NamedColor::DarkRed),
            "dark_purple" => Ok(NamedColor::DarkPurple),
            "gold" => Ok(NamedColor::Gold),
            "gray" => Ok(NamedColor::Gray),
            "dark_gray" => Ok(NamedColor::DarkGray),
            "blue" => Ok(NamedColor::Blue),
            "green" => Ok(NamedColor::Green),
            "aqua" => Ok(NamedColor::Aqua),
            "red" => Ok(NamedColor::Red),
            "light_purple" => Ok(NamedColor::LightPurple),
            "yellow" => Ok(NamedColor::Yellow),
            "white" => Ok(NamedColor::White),
            _ => Err(ColorError),
        }
    }
}

impl TryFrom<&str> for RgbColor {
    type Error = ColorError;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        let digits = value.strip_prefix('#').ok_or(ColorError)?;
        let rgb = i32::from_str_radix(digits, 16).map_err(|_| ColorError)?;
        if !(0..=0xFFFFFF).contains(&rgb) {
            return Err(ColorError);
        }
        Ok(RgbColor {
            r: (rgb >> 16) as u8,
            g: (rgb >> 8) as u8,
            b: rgb as u8,
        })
    }
}

impl Serialize for Color {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        format!("{self}").serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Color {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_str(ColorVisitor)
    }
}

struct ColorVisitor;

impl Visitor<'_> for ColorVisitor {
    type Value = Color;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "a hex color (#rrggbb) or a named color")
    }

    fn visit_str<E: serde::de::Error>(self, s: &str) -> Result<Self::Value, E> {
        Color::try_from(s).map_err(|_| {
            if s.starts_with('#') {
                E::custom(format_args!("Invalid color value: {s}"))
            } else {
                E::custom(format_args!("Invalid color name: {s}"))
            }
        })
    }
}

impl fmt::Display for Color {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Color::Rgb(rgb) => rgb.fmt(f),
            Color::Named(normal) => normal.fmt(f),
        }
    }
}

impl fmt::Display for RgbColor {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
    }
}

impl fmt::Display for NamedColor {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}", self.name())
    }
}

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

    #[test]
    fn equal_named_and_rgb_colors_share_an_ordered_set_entry() {
        use std::collections::BTreeSet;

        for named in [NamedColor::Black, NamedColor::Red, NamedColor::White] {
            let rgb = Color::Rgb(named.into());
            let named = Color::Named(named);
            assert_eq!(named, rgb);
            assert_eq!(named.cmp(&rgb), std::cmp::Ordering::Equal);
            assert_eq!(named.partial_cmp(&rgb), Some(std::cmp::Ordering::Equal));
            let colors = BTreeSet::from([named, rgb]);
            assert_eq!(colors.len(), 1);
        }
    }

    #[test]
    fn colors() {
        assert_eq!(
            Color::try_from("#aBcDeF"),
            Ok(RgbColor::new(0xab, 0xcd, 0xef).into())
        );
        assert_eq!(
            Color::try_from("#fFfFfF"),
            Ok(RgbColor::new(255, 255, 255).into())
        );
        assert_eq!(Color::try_from("#000000"), Ok(NamedColor::Black.into()));
        assert_eq!(Color::try_from("red"), Ok(NamedColor::Red.into()));
        assert_eq!(Color::try_from("blue"), Ok(NamedColor::Blue.into()));
        assert!(Color::try_from("#ffTf00").is_err());
        assert!(Color::try_from("#ffš00").is_err());
        assert!(Color::try_from("#1000000").is_err());
        assert!(Color::try_from("#-1").is_err());
        assert!(Color::try_from("#").is_err());
        assert!(Color::try_from("reset").is_err());
        assert_eq!(
            Color::try_from("#f80"),
            Ok(RgbColor::new(0, 0x0f, 0x80).into())
        );
        assert_eq!(
            Color::try_from("#+ff"),
            Ok(RgbColor::new(0, 0, 0xff).into())
        );
        assert_eq!(Color::try_from("#00000000"), Ok(NamedColor::Black.into()));
    }
}
