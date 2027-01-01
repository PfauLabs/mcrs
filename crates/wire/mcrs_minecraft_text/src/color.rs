use std::cmp::Ordering;
use std::fmt;
use std::hash::{Hash, Hasher};

use mcrs_minecraft_wire::Hex;
use serde::{Deserialize, Deserializer, Serialize, Serializer, de, ser};

#[derive(Debug, Eq, Clone, Copy)]
pub enum Color {
    Rgb(RgbColor),
    Named(NamedColor),
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct RgbColor {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum NamedColor {
    Black,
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

struct Row {
    name: &'static str,
    code: char,
    rgb: RgbColor,
}

const fn row(name: &'static str, code: char, [r, g, b]: [u8; 3]) -> Row {
    Row {
        name,
        code,
        rgb: RgbColor { r, g, b },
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

    const fn row(self) -> Row {
        match self {
            Self::Black => row("black", '0', [0, 0, 0]),
            Self::DarkBlue => row("dark_blue", '1', [0, 0, 170]),
            Self::DarkGreen => row("dark_green", '2', [0, 170, 0]),
            Self::DarkAqua => row("dark_aqua", '3', [0, 170, 170]),
            Self::DarkRed => row("dark_red", '4', [170, 0, 0]),
            Self::DarkPurple => row("dark_purple", '5', [170, 0, 170]),
            Self::Gold => row("gold", '6', [255, 170, 0]),
            Self::Gray => row("gray", '7', [170, 170, 170]),
            Self::DarkGray => row("dark_gray", '8', [85, 85, 85]),
            Self::Blue => row("blue", '9', [85, 85, 255]),
            Self::Green => row("green", 'a', [85, 255, 85]),
            Self::Aqua => row("aqua", 'b', [85, 255, 255]),
            Self::Red => row("red", 'c', [255, 85, 85]),
            Self::LightPurple => row("light_purple", 'd', [255, 85, 255]),
            Self::Yellow => row("yellow", 'e', [255, 255, 85]),
            Self::White => row("white", 'f', [255, 255, 255]),
        }
    }

    pub fn from_index(index: usize) -> Option<Self> {
        Self::ALL.get(index).copied()
    }

    pub fn from_hex_digit(code: char) -> Option<Self> {
        let code = code.to_ascii_lowercase();
        Self::ALL.into_iter().find(|color| color.row().code == code)
    }

    fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|color| color.row().name == name)
    }
}

impl RgbColor {
    fn hex_text(self) -> [u8; 7] {
        const fn digit(nibble: u8) -> u8 {
            match nibble {
                0..=9 => b'0' + nibble,
                _ => b'A' - 10 + nibble,
            }
        }
        let Self { r, g, b } = self;
        [
            b'#',
            digit(r >> 4),
            digit(r & 15),
            digit(g >> 4),
            digit(g & 15),
            digit(b >> 4),
            digit(b & 15),
        ]
    }

    fn from_hex_number(number: &str) -> Option<Self> {
        let value = match number.strip_prefix('-') {
            Some(digits) => Hex::parse_u32(digits).filter(|&value| value == 0),
            None => Hex::parse_u32(number.strip_prefix('+').unwrap_or(number)),
        }?;
        match value.to_be_bytes() {
            [0, r, g, b] => Some(Self { r, g, b }),
            _ => None,
        }
    }
}

impl Color {
    pub const AQUA: Self = Self::Named(NamedColor::Aqua);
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

    fn value(self) -> RgbColor {
        match self {
            Self::Rgb(rgb) => rgb,
            Self::Named(named) => named.into(),
        }
    }
}

impl From<NamedColor> for RgbColor {
    fn from(named: NamedColor) -> Self {
        named.row().rgb
    }
}

impl From<RgbColor> for Color {
    fn from(rgb: RgbColor) -> Self {
        Self::Rgb(rgb)
    }
}

impl From<NamedColor> for Color {
    fn from(named: NamedColor) -> Self {
        Self::Named(named)
    }
}

impl PartialEq for Color {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Named(left), Self::Named(right)) => left == right,
            _ => self.value() == other.value(),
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
        self.value().cmp(&other.value())
    }
}

impl Hash for Color {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.value().hash(state);
    }
}

impl fmt::Display for Color {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Rgb(rgb) => rgb.fmt(f),
            Self::Named(named) => named.fmt(f),
        }
    }
}

impl fmt::Display for RgbColor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(str::from_utf8(&self.hex_text()).map_err(|_| fmt::Error)?)
    }
}

impl fmt::Display for NamedColor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.row().name)
    }
}

impl Serialize for Color {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Named(named) => serializer.serialize_str(named.row().name),
            Self::Rgb(rgb) => {
                let text = rgb.hex_text();
                serializer.serialize_str(str::from_utf8(&text).map_err(ser::Error::custom)?)
            }
        }
    }
}

impl<'de> Deserialize<'de> for Color {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_str(ColorVisitor)
    }
}

struct ColorVisitor;

impl de::Visitor<'_> for ColorVisitor {
    type Value = Color;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a hex color (#rrggbb) or a named color")
    }

    fn visit_str<E: de::Error>(self, text: &str) -> Result<Color, E> {
        match text.strip_prefix('#') {
            Some(number) => RgbColor::from_hex_number(number)
                .map(Color::Rgb)
                .ok_or_else(|| E::custom(format_args!("Invalid color value: {text}"))),
            None => NamedColor::from_name(text)
                .map(Color::Named)
                .ok_or_else(|| E::custom(format_args!("Invalid color name: {text}"))),
        }
    }
}
