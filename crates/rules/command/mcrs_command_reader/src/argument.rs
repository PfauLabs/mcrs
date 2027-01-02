use crate::number::Number;
use crate::reader::{Reader, StringValue};
use core::convert::Infallible;
use mcrs_command_syntax::{
    LibraryError, Span, StringSpan, SuggestionBuilder, SyntaxError, starts_with_ignore_case,
};

pub trait ArgumentType {
    type Value<'a>;
    type Error;
}

pub trait Argument<S>: ArgumentType {
    fn parse<'a>(
        &self,
        reader: &mut Reader<'a>,
        source: &S,
    ) -> Result<Self::Value<'a>, SyntaxError<Self::Error>>;
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BoolArgument;

impl BoolArgument {
    pub fn suggest<T>(builder: &mut SuggestionBuilder<'_, '_, T>) {
        builder.suggest_matching(["true", "false"], starts_with_ignore_case);
    }

    pub fn read<E>(reader: &mut Reader<'_>) -> Result<bool, SyntaxError<E>> {
        let start = reader.cursor();
        let string = StringArgument::Phrase.read(reader)?;
        let value = StringValue::new(reader.input(), string);
        if value.is_empty() {
            return Err(SyntaxError::library(
                LibraryError::ExpectedBool,
                reader.cursor(),
            ));
        }
        if value == "true" {
            Ok(true)
        } else if value == "false" {
            Ok(false)
        } else {
            reader.set_cursor(start);
            Err(SyntaxError::library(
                LibraryError::InvalidBool(string),
                start,
            ))
        }
    }
}

impl ArgumentType for BoolArgument {
    type Value<'a> = bool;
    type Error = Infallible;
}

impl<S> Argument<S> for BoolArgument {
    fn parse(&self, reader: &mut Reader<'_>, _: &S) -> Result<bool, SyntaxError<Infallible>> {
        Self::read(reader)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NumberArgument<T> {
    pub min: T,
    pub max: T,
}

pub type IntegerArgument = NumberArgument<i32>;
pub type LongArgument = NumberArgument<i64>;
pub type FloatArgument = NumberArgument<f32>;
pub type DoubleArgument = NumberArgument<f64>;

const fn is_number_char(c: char) -> bool {
    matches!(c, '0'..='9' | '.' | '-')
}

const fn is_quote(c: char) -> bool {
    matches!(c, '"' | '\'')
}

const fn is_unquoted_char(c: char) -> bool {
    matches!(c, '0'..='9' | 'A'..='Z' | 'a'..='z' | '_' | '-' | '.' | '+')
}

impl<T: Number> NumberArgument<T> {
    pub const ANY: Self = Self {
        min: T::MIN,
        max: T::MAX,
    };

    pub fn read<E>(reader: &mut Reader<'_>) -> Result<T, SyntaxError<E>> {
        let token = reader.read_while(is_number_char);
        if token.is_empty() {
            return Err(SyntaxError::library(T::EXPECTED, reader.cursor()));
        }
        if let Some(value) = token
            .text(reader.input())
            .parse()
            .ok()
            .filter(|value| (T::MIN..=T::MAX).contains(value))
        {
            Ok(value)
        } else {
            reader.set_cursor(token.start);
            Err(SyntaxError::library(T::invalid(token), token.start))
        }
    }

    pub fn limits(&self) -> (Option<T>, Option<T>) {
        (
            (self.min != T::MIN).then_some(self.min),
            (self.max != T::MAX).then_some(self.max),
        )
    }
}

impl<T: Number> ArgumentType for NumberArgument<T> {
    type Value<'a> = T;
    type Error = Infallible;
}

impl<S, T: Number> Argument<S> for NumberArgument<T> {
    fn parse(&self, reader: &mut Reader<'_>, _: &S) -> Result<T, SyntaxError<Infallible>> {
        let start = reader.cursor();
        let value = Self::read(reader)?;
        let error = if value < self.min {
            T::too_low(value, self.min)
        } else if value > self.max {
            T::too_high(value, self.max)
        } else {
            return Ok(value);
        };
        reader.set_cursor(start);
        Err(SyntaxError::library(error, start))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StringArgument {
    Word,
    Phrase,
    Greedy,
}

impl StringArgument {
    pub fn read<E>(self, reader: &mut Reader<'_>) -> Result<StringSpan, SyntaxError<E>> {
        match self {
            StringArgument::Word => Ok(StringSpan {
                span: reader.read_while(is_unquoted_char),
                quoted: false,
            }),
            StringArgument::Phrase => match reader.peek() {
                Some(quote) if is_quote(quote) => {
                    reader.accept(quote);
                    read_quoted_body(reader, quote)
                }
                _ => Ok(StringSpan {
                    span: reader.read_while(is_unquoted_char),
                    quoted: false,
                }),
            },
            StringArgument::Greedy => {
                let start = reader.cursor();
                reader.set_cursor(reader.input().len());
                Ok(StringSpan {
                    span: reader.span_from(start),
                    quoted: false,
                })
            }
        }
    }
}

fn read_quoted_body<E>(
    reader: &mut Reader<'_>,
    terminator: char,
) -> Result<StringSpan, SyntaxError<E>> {
    let start = reader.cursor();
    loop {
        let Some(c) = reader.read() else {
            return Err(SyntaxError::library(
                LibraryError::ExpectedEndOfQuote,
                reader.cursor(),
            ));
        };
        if c == '\\' {
            match reader.peek() {
                Some(next) if next == terminator || next == '\\' => {
                    reader.read();
                }
                Some(next) => {
                    return Err(SyntaxError::library(
                        LibraryError::InvalidEscape(next),
                        reader.cursor(),
                    ));
                }
                None => {
                    return Err(SyntaxError::library(
                        LibraryError::ExpectedEndOfQuote,
                        reader.cursor(),
                    ));
                }
            }
        } else if c == terminator {
            return Ok(StringSpan {
                span: Span::new(start, reader.cursor() - c.len_utf8()),
                quoted: true,
            });
        }
    }
}

impl ArgumentType for StringArgument {
    type Value<'a> = StringValue<'a>;
    type Error = Infallible;
}

impl<S> Argument<S> for StringArgument {
    fn parse<'a>(
        &self,
        reader: &mut Reader<'a>,
        _: &S,
    ) -> Result<StringValue<'a>, SyntaxError<Infallible>> {
        let string = self.read(reader)?;
        Ok(StringValue::new(reader.input(), string))
    }
}
