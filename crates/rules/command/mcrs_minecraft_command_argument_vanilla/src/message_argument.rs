use crate::entity::{EntityArgument, EntityError, Selector};
use core::fmt;
use mcrs_command_reader::{Argument, Reader};
use mcrs_command_syntax::{ErrorKind, SyntaxError};
use mcrs_minecraft_command::{ErrorText, Source};
use mcrs_minecraft_text::Text;

pub const MAX_MESSAGE_LENGTH: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MessageArgument;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MessageError {
    TooLong { length: usize },
    Entity(EntityError),
}

impl fmt::Display for MessageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MessageError::TooLong { length } => write!(
                f,
                "the message has {length} UTF-16 code units, more than {MAX_MESSAGE_LENGTH}"
            ),
            MessageError::Entity(error) => fmt::Display::fmt(error, f),
        }
    }
}

impl core::error::Error for MessageError {}

impl ErrorText for MessageError {
    fn text(&self, input: &str) -> Text {
        match self {
            MessageError::TooLong { length } => Text::translate_args(
                "argument.message.too_long",
                vec![
                    i32::try_from(*length).unwrap_or(i32::MAX).into(),
                    i32::try_from(MAX_MESSAGE_LENGTH).unwrap_or(i32::MAX).into(),
                ],
            ),
            MessageError::Entity(error) => error.text(input),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub enum MessagePart<'p, 'a> {
    Text(&'a str),
    Selector(&'p Selector<'a>),
}

#[derive(Clone, Debug, PartialEq)]
pub enum PartError<E> {
    Syntax(SyntaxError<EntityError>),
    Part(E),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MessageText<'a> {
    input: &'a str,
    start: usize,
}

impl<'a> MessageText<'a> {
    #[must_use]
    pub fn text(&self) -> &'a str {
        self.input.get(self.start..).unwrap_or_default()
    }

    pub fn parts<L, E>(
        &self,
        source: &Source<'_, L>,
        each: impl FnMut(MessagePart<'_, 'a>) -> Result<(), E>,
    ) -> Result<(), PartError<E>> {
        visit_parts(self.input, self.start, source, each)
    }
}

fn visit_parts<'a, L, E>(
    input: &'a str,
    start: usize,
    source: &Source<'_, L>,
    mut each: impl FnMut(MessagePart<'_, 'a>) -> Result<(), E>,
) -> Result<(), PartError<E>> {
    let mut text_start = start;
    if source.level.can_use_selectors() {
        let mut cursor = start;
        while let Some(offset) = input.get(cursor..).and_then(|rest| rest.find('@')) {
            let at = cursor + offset;
            let mut reader = Reader::at(input, at);
            match EntityArgument::ENTITIES.parse(&mut reader, source) {
                Ok(selector) => {
                    if let Some(text) = input.get(text_start..at).filter(|text| !text.is_empty()) {
                        each(MessagePart::Text(text)).map_err(PartError::Part)?;
                    }
                    each(MessagePart::Selector(&selector)).map_err(PartError::Part)?;
                    cursor = reader.cursor();
                    text_start = cursor;
                }
                Err(SyntaxError {
                    kind:
                        ErrorKind::Argument(
                            EntityError::SelectorMissing | EntityError::SelectorUnknown(_),
                        ),
                    ..
                }) => cursor = at + '@'.len_utf8(),
                Err(error) => return Err(PartError::Syntax(error)),
            }
        }
    }
    if let Some(text) = input.get(text_start..).filter(|text| !text.is_empty()) {
        each(MessagePart::Text(text)).map_err(PartError::Part)?;
    }
    Ok(())
}

impl<L> Argument<Source<'_, L>> for MessageArgument {
    type Value<'a> = MessageText<'a>;
    type Error = MessageError;

    fn parse<'a>(
        &self,
        reader: &mut Reader<'a>,
        source: &Source<'_, L>,
    ) -> Result<MessageText<'a>, SyntaxError<MessageError>> {
        let input = reader.input();
        let start = reader.cursor();
        let text = input.get(start..).unwrap_or_default();
        let length = mcrs_minecraft_wire::utf16_len(text);
        if length > MAX_MESSAGE_LENGTH {
            return Err(SyntaxError::unplaced(MessageError::TooLong { length }));
        }
        visit_parts(input, start, source, |_| Ok::<(), core::convert::Infallible>(())).map_err(
            |error| match error {
                PartError::Syntax(error) => error.map_into::<MessageError>(),
                PartError::Part(never) => match never {},
            },
        )?;
        reader.set_cursor(input.len());
        Ok(MessageText { input, start })
    }
}

impl From<EntityError> for MessageError {
    fn from(error: EntityError) -> Self {
        MessageError::Entity(error)
    }
}
