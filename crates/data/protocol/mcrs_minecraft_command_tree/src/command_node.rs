use crate::parser_properties::{ParserProperties, decode_properties};
use crate::suggestion_type::SuggestionType;
use mcrs_minecraft_wire::{Decode, Encode, ErrorKind, Result, Sink, VarInt};
use std::borrow::Cow;

#[derive(Clone, Debug, PartialEq)]
pub enum CommandNodeKind<'a> {
    Root,
    Literal(Cow<'a, str>),
    Argument {
        name: Cow<'a, str>,
        parser: ArgumentParser<'a>,
        suggestions: Option<SuggestionType<'a>>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct ArgumentParser<'a> {
    pub id: VarInt,
    pub properties: ParserProperties<'a>,
}

pub const KIND_MASK: u8 = 0x03;
pub const EXECUTABLE: u8 = 0x04;
pub const REDIRECT: u8 = 0x08;
pub const SUGGESTIONS: u8 = 0x10;
pub const RESTRICTED: u8 = 0x20;
pub const DEFINED_FLAGS: u8 = KIND_MASK | EXECUTABLE | REDIRECT | SUGGESTIONS | RESTRICTED;
pub const KIND_LITERAL: u8 = 1;
pub const KIND_ARGUMENT: u8 = 2;

#[derive(Clone, Debug, PartialEq)]
pub struct CommandNode<'a> {
    pub kind: CommandNodeKind<'a>,
    pub children: Vec<VarInt>,
    pub redirect: Option<VarInt>,
    pub executable: bool,
    pub restricted: bool,
}

impl Encode for CommandNode<'_> {
    fn encode(&self, out: &mut impl Sink) -> Result<()> {
        let (kind, suggestions) = match &self.kind {
            CommandNodeKind::Root => (0, false),
            CommandNodeKind::Literal(_) => (KIND_LITERAL, false),
            CommandNodeKind::Argument { suggestions, .. } => (KIND_ARGUMENT, suggestions.is_some()),
        };
        let flags = kind
            | if self.executable { EXECUTABLE } else { 0 }
            | if self.redirect.is_some() { REDIRECT } else { 0 }
            | if suggestions { SUGGESTIONS } else { 0 }
            | if self.restricted { RESTRICTED } else { 0 };
        flags.encode(out)?;
        self.children.encode(out)?;
        if let Some(redirect) = self.redirect {
            redirect.encode(out)?;
        }
        match &self.kind {
            CommandNodeKind::Root => {}
            CommandNodeKind::Literal(name) => name.as_ref().encode(out)?,
            CommandNodeKind::Argument {
                name,
                parser,
                suggestions,
            } => {
                name.as_ref().encode(out)?;
                parser.id.encode(out)?;
                parser.properties.encode(out)?;
                if let Some(suggestions) = suggestions {
                    suggestions.encode(out)?;
                }
            }
        }
        Ok(())
    }
}

impl<'a> Decode<'a> for CommandNode<'a> {
    fn decode(r: &mut &'a [u8]) -> Result<Self> {
        let flags = u8::decode(r)?;
        let children = Vec::decode(r)?;
        let redirect = (flags & REDIRECT != 0)
            .then(|| VarInt::decode(r))
            .transpose()?;
        let kind = match flags & KIND_MASK {
            0 => CommandNodeKind::Root,
            KIND_LITERAL => CommandNodeKind::Literal(Cow::decode(r)?),
            KIND_ARGUMENT => {
                let name = Cow::decode(r)?;
                let id = VarInt::decode(r)?;
                let properties = decode_properties(id, r)?;
                let suggestions = (flags & SUGGESTIONS != 0)
                    .then(|| SuggestionType::decode(r))
                    .transpose()?;
                CommandNodeKind::Argument {
                    name,
                    parser: ArgumentParser { id, properties },
                    suggestions,
                }
            }
            other => {
                return Err(ErrorKind::UnknownTag {
                    ty: "CommandNode",
                    tag: i32::from(other),
                }
                .into());
            }
        };
        Ok(Self {
            kind,
            children,
            redirect,
            executable: flags & EXECUTABLE != 0,
            restricted: flags & RESTRICTED != 0,
        })
    }
}
