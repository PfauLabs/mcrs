use core::fmt;
use mcrs_command_reader::StringValue;
use mcrs_command_syntax::{ErrorKind, LibraryError, Span, StringSpan, SyntaxError};
use mcrs_minecraft_nbt::Tag;
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_snbt::SnbtError;
use mcrs_minecraft_text::{ClickEvent, Color, Style, Text, TranslateArg};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ResourceError {
    IdInvalid,
    ResourceNotFound {
        span: Span,
        registry: ResourceLocation<'static>,
    },
    ResourceTagNotFound {
        span: Span,
        registry: ResourceLocation<'static>,
    },
}

impl fmt::Display for ResourceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            ResourceError::IdInvalid => "invalid identifier",
            ResourceError::ResourceNotFound { .. } => "unknown registry entry",
            ResourceError::ResourceTagNotFound { .. } => "unknown registry tag",
        })
    }
}

impl core::error::Error for ResourceError {}

pub trait ErrorText {
    fn text(&self, input: &str) -> Text;
}

pub fn string_text(input: &str, string: StringSpan) -> Text {
    StringValue::new(input, string)
        .chars()
        .collect::<String>()
        .into()
}

pub fn span_text(input: &str, span: Span) -> Text {
    Text::plain(span.text(input).to_owned())
}

pub fn identifier_text(input: &str, span: Span) -> Text {
    Text::plain(identifier_string(input, span))
}

pub fn identifier_string(input: &str, span: Span) -> String {
    let text = span.text(input);
    ResourceLocation::read(text)
        .ok()
        .map_or_else(|| text.to_owned(), |id| id.to_string())
}

fn bound(key: &'static str, limit: Tag, value: Tag) -> Text {
    Text::translate_args(
        key,
        vec![TranslateArg::Number(limit), TranslateArg::Number(value)],
    )
}

fn library_text(input: &str, error: LibraryError) -> Text {
    use LibraryError::{
        DoubleTooHigh, DoubleTooLow, ExpectedBool, ExpectedDouble, ExpectedEndOfQuote,
        ExpectedFloat, ExpectedInt, ExpectedLong, ExpectedSeparator, ExpectedSymbol, FloatTooHigh,
        FloatTooLow, IntegerTooHigh, IntegerTooLow, InvalidBool, InvalidDouble, InvalidEscape,
        InvalidFloat, InvalidInt, InvalidLong, LongTooHigh, LongTooLow, UnknownArgument,
        UnknownCommand,
    };
    match error {
        DoubleTooLow { value, min } => {
            bound("argument.double.low", Tag::Double(min), Tag::Double(value))
        }
        DoubleTooHigh { value, max } => {
            bound("argument.double.big", Tag::Double(max), Tag::Double(value))
        }
        FloatTooLow { value, min } => {
            bound("argument.float.low", Tag::Float(min), Tag::Float(value))
        }
        FloatTooHigh { value, max } => {
            bound("argument.float.big", Tag::Float(max), Tag::Float(value))
        }
        IntegerTooLow { value, min } => {
            bound("argument.integer.low", Tag::Int(min), Tag::Int(value))
        }
        IntegerTooHigh { value, max } => {
            bound("argument.integer.big", Tag::Int(max), Tag::Int(value))
        }
        LongTooLow { value, min } => bound("argument.long.low", Tag::Long(min), Tag::Long(value)),
        LongTooHigh { value, max } => bound("argument.long.big", Tag::Long(max), Tag::Long(value)),
        ExpectedEndOfQuote => Text::translate("parsing.quote.expected.end", vec![]),
        InvalidEscape(c) => {
            Text::translate("parsing.quote.escape", vec![Text::plain(c.to_string())])
        }
        InvalidBool(text) => {
            Text::translate("parsing.bool.invalid", vec![string_text(input, text)])
        }
        ExpectedBool => Text::translate("parsing.bool.expected", vec![]),
        InvalidInt(token) => Text::translate("parsing.int.invalid", vec![span_text(input, token)]),
        ExpectedInt => Text::translate("parsing.int.expected", vec![]),
        InvalidLong(token) => {
            Text::translate("parsing.long.invalid", vec![span_text(input, token)])
        }
        ExpectedLong => Text::translate("parsing.long.expected", vec![]),
        InvalidDouble(token) => {
            Text::translate("parsing.double.invalid", vec![span_text(input, token)])
        }
        ExpectedDouble => Text::translate("parsing.double.expected", vec![]),
        InvalidFloat(token) => {
            Text::translate("parsing.float.invalid", vec![span_text(input, token)])
        }
        ExpectedFloat => Text::translate("parsing.float.expected", vec![]),
        ExpectedSymbol(c) => Text::translate("parsing.expected", vec![Text::plain(c.to_string())]),
        UnknownCommand => Text::translate("command.unknown.command", vec![]),
        UnknownArgument => Text::translate("command.unknown.argument", vec![]),
        ExpectedSeparator => Text::translate("command.expected.separator", vec![]),
        _ => Text::plain(error.to_string()),
    }
}

impl ErrorText for ResourceError {
    fn text(&self, input: &str) -> Text {
        let registry = |registry: ResourceLocation<'static>| Text::plain(registry.to_string());
        match *self {
            ResourceError::IdInvalid => Text::translate("argument.id.invalid", vec![]),
            ResourceError::ResourceNotFound { span, registry: r } => Text::translate(
                "argument.resource.not_found",
                vec![identifier_text(input, span), registry(r)],
            ),
            ResourceError::ResourceTagNotFound { span, registry: r } => Text::translate(
                "argument.resource_tag.not_found",
                vec![identifier_text(input, span), registry(r)],
            ),
        }
    }
}

pub fn snbt_text(input: &str, error: SnbtError) -> Text {
    let mut with = Vec::new();
    let mut argument = String::new();
    if error.kind.write_argument(input, &mut argument).is_ok() && !argument.is_empty() {
        with.push(Text::plain(argument));
    }
    Text::translate(error.kind.key(), with)
}

pub fn error_message<E: ErrorText>(input: &str, error: &SyntaxError<E>) -> Text {
    match &error.kind {
        ErrorKind::Library(kind) => library_text(input, *kind),
        ErrorKind::Argument(kind) => kind.text(input),
    }
}

const CONTEXT_AMOUNT: usize = 10;

fn before(input: &str, position: usize) -> &str {
    input
        .get(..input.floor_char_boundary(position))
        .unwrap_or_default()
}

fn context_parts(input: &str, position: usize) -> (&'static str, &str) {
    let before = before(input, position);
    let mut starts = before.char_indices().rev().map(|(offset, _)| offset);
    let from = starts.nth(CONTEXT_AMOUNT - 1).unwrap_or_default();
    let ellipsis = if starts.next().is_some() { "..." } else { "" };
    (ellipsis, before.get(from..).unwrap_or_default())
}

pub fn parse_error_line<E: ErrorText>(input: &str, error: &SyntaxError<E>) -> Text {
    let message = error_message(input, error);
    let Some(at) = error.position else {
        return message;
    };
    let position = before(input, at).chars().count();
    let (ellipsis, shown) = context_parts(input, at);
    let context = format!("{ellipsis}{shown}<--[HERE]");
    Text::translate(
        "command.context.parse_error",
        vec![
            message,
            Text::plain(position.to_string()),
            Text::plain(context),
        ],
    )
}

fn error_context(input: &str, position: usize) -> Text {
    let position = input.floor_char_boundary(position);
    let mut context = Text::plain("");
    for part in <[&str; 2]>::from(context_parts(input, position)) {
        if !part.is_empty() {
            context = context.child(part.to_owned());
        }
    }
    if let Some(rest) = input.get(position..).filter(|rest| !rest.is_empty()) {
        context = context.child(
            Text::plain(rest.to_owned()).styled(Style::new().color(Color::RED).underlined()),
        );
    }
    context
        .child(
            Text::translate("command.context.here", vec![])
                .styled(Style::new().color(Color::RED).italic()),
        )
        .styled(
            Style::new()
                .color(Color::GRAY)
                .click(ClickEvent::SuggestCommand {
                    command: format!("/{input}").into(),
                }),
        )
}

#[must_use]
pub fn failure_line(text: Text) -> Text {
    Text::plain("")
        .child(text)
        .styled(Style::new().color(Color::RED))
}

pub fn error_feedback<E: ErrorText>(input: &str, error: &SyntaxError<E>) -> (Text, Option<Text>) {
    (
        failure_line(error_message(input, error)),
        error
            .position
            .map(|position| failure_line(error_context(input, position))),
    )
}
