use mcrs_minecraft_item::DyeColor;
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_text::{ItemHover, Style, Text as Component, field_name};
use serde::{Deserialize, Serialize};

use crate::Text;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(from = "NbtTag")]
pub struct SignText {
    pub messages: Box<[Text; 4]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub filtered_messages: Option<Box<[Text; 4]>>,
    pub color: DyeColor,
    pub has_glowing_text: bool,
}

impl Default for SignText {
    fn default() -> Self {
        Self {
            messages: Box::new(std::array::from_fn(|_| Text::Plain(String::new()))),
            filtered_messages: None,
            color: DyeColor::Black,
            has_glowing_text: false,
        }
    }
}

impl From<NbtTag> for SignText {
    fn from(tag: NbtTag) -> Self {
        match tag {
            NbtTag::Compound(side) => Self::read(&side),
            _ => Self::default(),
        }
    }
}

impl SignText {
    pub(crate) fn read(side: &NbtCompound) -> Self {
        first_readable(side.get("messages")).map_or_else(Self::default, |messages| {
            Self::with_messages(side, messages)
        })
    }

    fn with_messages(side: &NbtCompound, messages: Box<[Text; 4]>) -> Self {
        Self {
            filtered_messages: side
                .get("filtered_messages")
                .and_then(all_valid)
                .filter(|filtered| *filtered != messages),
            color: side
                .get("color")
                .and_then(NbtTag::extract_string)
                .and_then(DyeColor::named)
                .unwrap_or(DyeColor::Black),
            has_glowing_text: side
                .get("has_glowing_text")
                .and_then(number)
                .is_some_and(|value| value.fraction() != 0.0),
            messages,
        }
    }

    pub(crate) fn repaired(tag: NbtTag) -> Option<NbtTag> {
        let NbtTag::Compound(ref held) = tag else {
            return None;
        };
        let messages = first_readable(held.get("messages"))?;
        let read = Self::with_messages(held, messages);
        let loaded = mcrs_minecraft_nbt_serde::to_nbt_compound(&read).ok()?;
        let NbtTag::Compound(mut side) = tag else {
            return None;
        };
        side.child_tags
            .retain(|(key, _)| key != "filtered_messages");
        for (key, value) in loaded.child_tags {
            side.put(&key, value);
        }
        Some(NbtTag::Compound(side))
    }
}

fn first_readable(tag: Option<&NbtTag>) -> Option<Box<[Text; 4]>> {
    let Some(NbtTag::List(lines)) = tag else {
        return None;
    };
    let mut readable = lines
        .iter()
        .cloned()
        .filter_map(|line| readable(line, any))
        .map(Text::from);
    Some(Box::new([
        readable.next()?,
        readable.next()?,
        readable.next()?,
        readable.next()?,
    ]))
}

fn all_valid(tag: &NbtTag) -> Option<Box<[Text; 4]>> {
    let NbtTag::List(lines) = tag else {
        return None;
    };
    let lines: &[NbtTag; 4] = lines.as_slice().try_into().ok()?;
    lines
        .iter()
        .all(is_component)
        .then(|| Box::new(lines.clone().map(Text::from)))
}

fn component(tag: &NbtTag) -> Option<Component> {
    mcrs_minecraft_nbt_serde::from_tag(tag.clone()).ok()
}

fn is_component(tag: &NbtTag) -> bool {
    matches!(tag, NbtTag::String(_)) || component(tag).is_some()
}

fn any(_: &Component) -> bool {
    true
}

pub(crate) fn readable(tag: NbtTag, valid: impl Fn(&Component) -> bool + Copy) -> Option<NbtTag> {
    let shown = |tag: &NbtTag| component(tag).is_some_and(|text| valid(&text));
    if matches!(tag, NbtTag::String(_)) || shown(&tag) {
        return Some(tag);
    }
    let NbtTag::Compound(mut map) = tag else {
        return None;
    };
    map.child_tags = std::mem::take(&mut map.child_tags)
        .into_iter()
        .filter_map(|(key, value)| readable_field(key, value, valid))
        .collect();
    Some(NbtTag::Compound(map)).filter(shown)
}

fn readable_field(
    key: String,
    value: NbtTag,
    valid: impl Fn(&Component) -> bool + Copy,
) -> Option<(String, NbtTag)> {
    if key == field_name::EXTRA {
        let NbtTag::List(children) = value else {
            return None;
        };
        let children: Vec<_> = children
            .into_iter()
            .filter_map(|child| readable(child, valid))
            .collect();
        return (!children.is_empty()).then_some((key, NbtTag::List(children)));
    }
    let mut alone = NbtCompound::new();
    alone.put(&key, value.clone());
    let mut shown =
        mcrs_minecraft_nbt_serde::from_tag::<Style<ItemHover>>(NbtTag::Compound(alone.clone()))
            .is_ok();
    if key == field_name::CLICK_EVENT || key == field_name::HOVER_EVENT {
        alone.put("text", "");
        shown &= component(&NbtTag::Compound(alone)).is_some_and(|text| valid(&text));
    }
    shown.then_some((key, value))
}

pub(crate) enum Number {
    Whole(i64),
    Fraction(f64),
}

pub(crate) fn number(tag: &NbtTag) -> Option<Number> {
    match tag {
        NbtTag::Byte(value) => Some(Number::Whole(i64::from(*value))),
        NbtTag::Short(value) => Some(Number::Whole(i64::from(*value))),
        NbtTag::Int(value) => Some(Number::Whole(i64::from(*value))),
        NbtTag::Long(value) => Some(Number::Whole(*value)),
        NbtTag::Float(value) => Some(Number::Fraction(f64::from(*value))),
        NbtTag::Double(value) => Some(Number::Fraction(*value)),
        _ => None,
    }
}

impl Number {
    pub(crate) fn whole(&self) -> i64 {
        match self {
            Number::Whole(value) => *value,
            Number::Fraction(value) => *value as i64,
        }
    }

    pub(crate) fn integer(&self, min: i64, max: i64) -> i64 {
        match self {
            Number::Whole(value) => *value,
            Number::Fraction(value) => (value.floor() as i64).clamp(min, max),
        }
    }

    pub(crate) fn fraction(&self) -> f64 {
        match self {
            Number::Whole(value) => *value as f64,
            Number::Fraction(value) => *value,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SignTexts {
    pub front_text: SignText,
    pub back_text: SignText,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct SignUpdate {
    pub front_text: Option<SignText>,
    pub back_text: Option<SignText>,
}

impl SignUpdate {
    pub fn from_compound(compound: &NbtCompound) -> Result<Self, mcrs_minecraft_nbt::Error> {
        mcrs_minecraft_nbt_serde::from_tag(NbtTag::Compound(compound.clone()))
    }

    #[must_use]
    pub fn applied_to(self, base: SignTexts) -> SignTexts {
        SignTexts {
            front_text: self.front_text.unwrap_or(base.front_text),
            back_text: self.back_text.unwrap_or(base.back_text),
        }
    }
}

impl SignTexts {
    pub fn from_compound(compound: &NbtCompound) -> Result<Self, mcrs_minecraft_nbt::Error> {
        SignUpdate::from_compound(compound).map(|update| update.applied_to(Self::default()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn red_front() -> NbtCompound {
        let mut front = NbtCompound::new();
        front.put_list("messages", vec![NbtTag::String("a".to_owned()); 4]);
        front.put_string("color", "red".to_owned());
        front.put_byte("has_glowing_text", 1);
        let mut compound = NbtCompound::new();
        compound.put("front_text", NbtTag::Compound(front));
        compound
    }

    #[test]
    fn a_compound_without_a_position_reads_its_sides() {
        let texts = SignTexts::from_compound(&red_front()).unwrap();
        assert_eq!(texts.front_text.color, DyeColor::Red);
        assert!(texts.front_text.has_glowing_text);
        assert_eq!(texts.back_text, SignText::default());
    }

    #[test]
    fn a_side_the_update_leaves_out_keeps_the_stored_one() {
        let stored = SignTexts {
            front_text: SignText::default(),
            back_text: SignText {
                color: DyeColor::Blue,
                ..SignText::default()
            },
        };
        let update = SignUpdate::from_compound(&red_front()).unwrap();
        let merged = update.applied_to(stored.clone());
        assert_eq!(merged.front_text.color, DyeColor::Red);
        assert_eq!(merged.back_text, stored.back_text);
        let empty = SignUpdate::from_compound(&NbtCompound::new()).unwrap();
        assert_eq!(empty.applied_to(stored.clone()), stored);
    }

    type Changes = &'static [(&'static str, Option<&'static str>)];

    const DEFAULT: Changes = &[
        ("messages", Some(r#"["","","",""]"#)),
        ("filtered_messages", None),
        ("color", Some(r#""black""#)),
        ("has_glowing_text", Some("0b")),
    ];
    const BLACK: Changes = &[("color", Some(r#""black""#))];
    const UNFILTERED: Changes = &[("filtered_messages", None)];
    const ROWS: &[(&str, Changes, Changes)] = &[
        ("valid", &[], &[]),
        ("unknown colour", &[("color", Some(r#""blurp""#))], BLACK),
        (
            "colour in upper case",
            &[("color", Some(r#""BLUE""#))],
            BLACK,
        ),
        ("colour as an Int", &[("color", Some("14"))], BLACK),
        (
            "glowing flag as a String",
            &[("has_glowing_text", Some(r#""x""#))],
            &[("has_glowing_text", Some("0b"))],
        ),
        (
            "3 filtered messages",
            &[("filtered_messages", Some(r#"["w","x","y"]"#))],
            UNFILTERED,
        ),
        (
            "invalid filtered message",
            &[("filtered_messages", Some(r#"["w",5,"y","z"]"#))],
            UNFILTERED,
        ),
        (
            "glowing flag as an Int of 256",
            &[("has_glowing_text", Some("256"))],
            &[],
        ),
        (
            "glowing flag as a Double",
            &[("has_glowing_text", Some("0.5d"))],
            &[],
        ),
        (
            "5 filtered messages",
            &[("filtered_messages", Some(r#"["w","x","y","z","v"]"#))],
            UNFILTERED,
        ),
        (
            "filtered message with an invalid style field",
            &[(
                "filtered_messages",
                Some(r#"[{text:"w",color:"nope"},"x","y","z"]"#),
            )],
            UNFILTERED,
        ),
        ("no messages", &[("messages", None)], DEFAULT),
        (
            "3 messages",
            &[("messages", Some(r#"["a","b","c"]"#))],
            DEFAULT,
        ),
        (
            "5 messages",
            &[("messages", Some(r#"["a","b","c","d","e"]"#))],
            &[],
        ),
        (
            "5 messages with an invalid message",
            &[("messages", Some(r#"["a",5,"c","d","e"]"#))],
            &[("messages", Some(r#"["a","c","d","e"]"#))],
        ),
        (
            "messages as a String",
            &[("messages", Some(r#""a""#))],
            DEFAULT,
        ),
        (
            "invalid message",
            &[("messages", Some(r#"["a",5,"c","d"]"#))],
            DEFAULT,
        ),
        (
            "message with an unknown text colour",
            &[(
                "messages",
                Some(r#"[{text:"a",color:"nope",bold:1b},"b","c","d"]"#),
            )],
            &[("messages", Some(r#"[{text:"a",bold:1b},"b","c","d"]"#))],
        ),
        (
            "message with other invalid style fields",
            &[(
                "messages",
                Some(
                    r#"[{text:"a",color:"gold",bold:"x",font:5,click_event:{action:"nope"}},"b","c","d"]"#,
                ),
            )],
            &[("messages", Some(r#"[{text:"a",color:"gold"},"b","c","d"]"#))],
        ),
        (
            "message with a dialog that does not decode",
            &[(
                "messages",
                Some(
                    r#"[{text:"a",bold:"x",click_event:{action:"show_dialog",dialog:{type:"mcrs:secret"}}},"b","c","d"]"#,
                ),
            )],
            &[(
                "messages",
                Some(
                    r#"[{text:"a",click_event:{action:"show_dialog",dialog:{type:"mcrs:secret"}}},"b","c","d"]"#,
                ),
            )],
        ),
        (
            "message with an invalid element of extra",
            &[(
                "messages",
                Some(r#"[{text:"a",bold:1b,extra:["x",5]},"b","c","d"]"#),
            )],
            &[(
                "messages",
                Some(r#"[{text:"a",bold:1b,extra:["x"]},"b","c","d"]"#),
            )],
        ),
        (
            "message with no content",
            &[("messages", Some(r#"[{bold:1b},"b","c","d"]"#))],
            DEFAULT,
        ),
        (
            "unknown colour and glowing flag as a String",
            &[
                ("color", Some(r#""blurp""#)),
                ("has_glowing_text", Some(r#""x""#)),
            ],
            &[
                ("color", Some(r#""black""#)),
                ("has_glowing_text", Some("0b")),
            ],
        ),
    ];

    fn front_of(changes: Changes) -> Result<SignText, String> {
        let mut fields = vec![
            ("messages", r#"["a","b","c","d"]"#),
            ("filtered_messages", r#"["w","b","c","d"]"#),
            ("color", r#""blue""#),
            ("has_glowing_text", "1b"),
        ];
        for &(name, value) in changes {
            fields.retain(|&(kept, _)| kept != name);
            fields.extend(value.map(|value| (name, value)));
        }
        let fields: Vec<_> = fields
            .iter()
            .map(|(name, value)| format!("{name}:{value}"))
            .collect();
        let text = format!("{{front_text:{{{}}}}}", fields.join(","));
        let NbtTag::Compound(sign) = mcrs_minecraft_snbt::parse_tag(&text).unwrap() else {
            panic!("{text} is not a compound");
        };
        SignTexts::from_compound(&sign)
            .map(|texts| texts.front_text)
            .map_err(|error| error.to_string())
    }

    #[test]
    fn an_invalid_field_of_a_side_is_repaired() {
        for &(case, saved, repaired) in ROWS {
            let want = front_of(repaired);
            assert!(want.is_ok(), "{case}");
            assert_eq!(front_of(saved), want, "{case}");
        }
    }
}
