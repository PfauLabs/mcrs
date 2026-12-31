use crate::argument_form::ArgumentForm;
use crate::number_range::NumberRange;
use mcrs_minecraft_keys::command_argument_type as parser;
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_text::RawText;
use mcrs_minecraft_wire::{Decode, Encode, ErrorKind, Result, Sink, VarInt};
use std::borrow::Cow;

#[derive(Clone, Debug, PartialEq)]
pub enum ParserProperties<'a> {
    None,
    Float(NumberRange<f32>),
    Double(NumberRange<f64>),
    Integer(NumberRange<i32>),
    Long(NumberRange<i64>),
    Time(NumberRange<i32>),
    Entity {
        single: bool,
        players_only: bool,
    },
    ScoreHolder {
        multiple: bool,
    },
    Center(bool),
    Registry(ResourceLocation<'a>),
    ContextKeySet(VarInt),
    Pattern {
        regex: Cow<'a, str>,
        message: Option<RawText<'a>>,
    },
}

impl Encode for ParserProperties<'_> {
    fn encode(&self, out: &mut impl Sink) -> Result<()> {
        match self {
            ParserProperties::None => Ok(()),
            ParserProperties::Float(range) => range.encode(out),
            ParserProperties::Double(range) => range.encode(out),
            ParserProperties::Integer(range) => range.encode(out),
            ParserProperties::Long(range) => range.encode(out),
            ParserProperties::Time(range) => range.encode(out),
            ParserProperties::Entity {
                single,
                players_only,
            } => (u8::from(*single) | (u8::from(*players_only) << 1)).encode(out),
            ParserProperties::ScoreHolder { multiple } => multiple.encode(out),
            ParserProperties::Center(center) => center.encode(out),
            ParserProperties::Registry(registry) => registry.encode(out),
            ParserProperties::ContextKeySet(id) => id.encode(out),
            ParserProperties::Pattern { regex, message } => {
                regex.as_ref().encode(out)?;
                message.is_some().encode(out)?;
                match message {
                    Some(message) => message.encode(out),
                    None => Ok(()),
                }
            }
        }
    }
}

pub(crate) fn decode_properties<'a>(id: VarInt, r: &mut &'a [u8]) -> Result<ParserProperties<'a>> {
    let key = usize::try_from(id.0)
        .ok()
        .and_then(|index| parser::ENTRIES.get(index))
        .ok_or(ErrorKind::UnknownTag {
            ty: "command_argument_type",
            tag: id.0,
        })?;
    let form = ArgumentForm::of_key(key);
    let is = |entry| *key == entry;
    let properties = if is(parser::FLOAT) {
        ParserProperties::Float(Decode::decode(r)?)
    } else if is(parser::DOUBLE) {
        ParserProperties::Double(Decode::decode(r)?)
    } else if is(parser::INTEGER) {
        ParserProperties::Integer(Decode::decode(r)?)
    } else if is(parser::LONG) {
        ParserProperties::Long(Decode::decode(r)?)
    } else if is(parser::TIME) {
        ParserProperties::Time(Decode::decode(r)?)
    } else if is(parser::ENTITY) {
        let flags = u8::decode(r)?;
        ParserProperties::Entity {
            single: flags & 0x01 != 0,
            players_only: flags & 0x02 != 0,
        }
    } else if is(parser::SCORE_HOLDER) {
        ParserProperties::ScoreHolder {
            multiple: bool::decode(r)?,
        }
    } else if is(parser::VEC2) || is(parser::VEC3) {
        ParserProperties::Center(bool::decode(r)?)
    } else if is(parser::PATTERN) {
        let regex = Cow::decode(r)?;
        let message = bool::decode(r)?.then(|| RawText::decode(r)).transpose()?;
        ParserProperties::Pattern { regex, message }
    } else if form == ArgumentForm::VarInt {
        ParserProperties::ContextKeySet(VarInt::decode(r)?)
    } else if matches!(form, ArgumentForm::Registry(_)) {
        ParserProperties::Registry(Decode::decode(r)?)
    } else {
        ParserProperties::None
    };
    Ok(properties)
}
