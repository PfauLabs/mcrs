use std::cmp::Ordering;
use std::fmt;
use std::hash::Hash;

use mcrs_minecraft_wire::Hex;
use serde::de::Visitor;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use thiserror::Error;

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
    pub const DARK_GRAY: Self = Self::Named(NamedColor::DarkGray);
    pub const DARK_GREEN: Self = Self::Named(NamedColor::DarkGreen);
    pub const DARK_PURPLE: Self = Self::Named(NamedColor::DarkPurple);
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
}

impl NamedColor {
    const ALL: [Self; 16] = [
        Self::Black,
        Self::DarkBlue,
        Self::DarkGreen,
        Self::DarkAqua,
        Self::DarkRed,
        Self::DarkPurple,
        Self::Gold,
        Self::Gray,
        Self::DarkGray,
        Self::Blue,
        Self::Green,
        Self::Aqua,
        Self::Red,
        Self::LightPurple,
        Self::Yellow,
        Self::White,
    ];

    #[must_use]
    pub fn from_index(index: usize) -> Option<Self> {
        Self::ALL.get(index).copied()
    }

    pub fn from_hex_digit(digit: char) -> Option<Self> {
        let digit = digit.to_ascii_lowercase();
        Self::ALL
            .into_iter()
            .find(|color| color.hex_digit() == digit)
    }
    pub const fn hex_digit(self) -> char {
        let (digit, _) = self.code();
        digit
    }
    pub const fn name(self) -> &'static str {
        let (_, name) = self.code();
        name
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
        Self::ALL
            .into_iter()
            .find(|color| color.name() == value)
            .ok_or(ColorError)
    }
}

impl TryFrom<&str> for RgbColor {
    type Error = ColorError;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        let digits = value.strip_prefix('#').ok_or(ColorError)?;
        let (negative, digits) = match digits.strip_prefix('-') {
            Some(digits) => (true, digits),
            None => (false, digits.strip_prefix('+').unwrap_or(digits)),
        };
        let rgb = Hex::parse_u32(digits)
            .filter(|&rgb| rgb <= 0xFF_FFFF && (!negative || rgb == 0))
            .ok_or(ColorError)?;
        Ok(RgbColor {
            r: (rgb >> 16) as u8,
            g: (rgb >> 8) as u8,
            b: rgb as u8,
        })
    }
}

impl Serialize for Color {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Named(named) => serializer.serialize_str(named.name()),
            Self::Rgb(rgb) => serializer.collect_str(rgb),
        }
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
        assert_eq!(Color::try_from("#-0"), Ok(NamedColor::Black.into()));
        assert_eq!(Color::try_from("#+0"), Ok(NamedColor::Black.into()));
        assert!(Color::try_from("#+").is_err());
        assert!(Color::try_from("#ffffffff").is_err());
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
