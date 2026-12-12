use crate::number_range::NumberRange;
use mcrs_minecraft_keys::command_argument_type as parser;
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_text::RawText;
use mcrs_minecraft_wire::{Decode, Encode, Error, Result, VarInt};
use std::borrow::Cow;
use std::io::Write;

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
    fn encode(&self, mut w: impl Write) -> Result<()> {
        match self {
            ParserProperties::None => Ok(()),
            ParserProperties::Float(range) => range.encode(w),
            ParserProperties::Double(range) => range.encode(w),
            ParserProperties::Integer(range) => range.encode(w),
            ParserProperties::Long(range) => range.encode(w),
            ParserProperties::Time(range) => range.encode(w),
            ParserProperties::Entity {
                single,
                players_only,
            } => (u8::from(*single) | (u8::from(*players_only) << 1)).encode(&mut w),
            ParserProperties::ScoreHolder { multiple } => multiple.encode(w),
            ParserProperties::Center(center) => center.encode(w),
            ParserProperties::Registry(registry) => registry.encode(w),
            ParserProperties::ContextKeySet(id) => id.encode(w),
            ParserProperties::Pattern { regex, message } => {
                regex.as_ref().encode(&mut w)?;
                message.is_some().encode(&mut w)?;
                match message {
                    Some(message) => message.encode(w),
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
        .ok_or_else(|| Error::invalid(format!("parser id {} is not in the registry", id.0)))?;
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
    } else if [
        parser::LOOT_TABLE,
        parser::LOOT_PREDICATE,
        parser::LOOT_MODIFIER,
        parser::CONTEXT_FLOAT_PROVIDER,
        parser::CONTEXT_INT_PROVIDER,
        parser::SLOT_SOURCE,
    ]
    .into_iter()
    .any(is)
    {
        ParserProperties::ContextKeySet(VarInt::decode(r)?)
    } else if [
        parser::RESOURCE_OR_TAG,
        parser::RESOURCE,
        parser::RESOURCE_SELECTOR,
    ]
    .into_iter()
    .any(is)
    {
        ParserProperties::Registry(Decode::decode(r)?)
    } else {
        ParserProperties::None
    };
    Ok(properties)
}
