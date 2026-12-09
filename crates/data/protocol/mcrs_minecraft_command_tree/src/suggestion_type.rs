use mcrs_minecraft_keys::command_suggestion_type as suggestion;
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_wire::{Decode, Encode, Error, Result, VarInt};
use std::borrow::Cow;
use std::io::Write;

#[derive(Clone, Debug, PartialEq)]
pub enum SuggestionType<'a> {
    Key(ResourceLocation<'a>),
    Literal(Vec<Cow<'a, str>>),
}

impl Encode for SuggestionType<'_> {
    fn encode(&self, mut w: impl Write) -> Result<()> {
        if matches!(self, SuggestionType::Key(key) if *key == suggestion::LITERAL) {
            return Err(Error::invalid(
                "the literal suggestion type needs its strings",
            ));
        }
        let key = match self {
            SuggestionType::Key(key) => *key,
            SuggestionType::Literal(_) => suggestion::LITERAL,
        };
        let index = suggestion::ENTRIES
            .iter()
            .position(|&entry| entry == key)
            .and_then(|index| i32::try_from(index).ok())
            .ok_or_else(|| {
                Error::invalid(format!("suggestion type {key} is not in the registry"))
            })?;
        VarInt(index).encode(&mut w)?;
        match self {
            SuggestionType::Key(_) => Ok(()),
            SuggestionType::Literal(strings) => strings.encode(w),
        }
    }
}

impl<'a> Decode<'a> for SuggestionType<'a> {
    fn decode(r: &mut &'a [u8]) -> Result<Self> {
        let id = VarInt::decode(r)?;
        let key = usize::try_from(id.0)
            .ok()
            .and_then(|index| suggestion::ENTRIES.get(index))
            .copied()
            .ok_or_else(|| {
                Error::invalid(format!(
                    "suggestion type id {} is not in the registry",
                    id.0
                ))
            })?;
        if key == suggestion::LITERAL {
            Ok(SuggestionType::Literal(Vec::decode(r)?))
        } else {
            Ok(SuggestionType::Key(key))
        }
    }
}
