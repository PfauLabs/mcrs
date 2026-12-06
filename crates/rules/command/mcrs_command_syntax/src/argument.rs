use crate::error::{LibraryError, SyntaxError};
use crate::number::Number;
use crate::reader::{Reader, StringValue};
use crate::span::StringSpan;
use crate::suggest::{SuggestionBuilder, starts_with_ignore_case};
use core::convert::Infallible;

pub trait Argument<S> {
    type Value<'a>;
    type Error;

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
        let string = reader.read_string()?;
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

impl<S> Argument<S> for BoolArgument {
    type Value<'a> = bool;
    type Error = Infallible;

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

impl<T: Number> NumberArgument<T> {
    pub const ANY: Self = Self {
        min: T::MIN,
        max: T::MAX,
    };

    pub fn limits(&self) -> (Option<T>, Option<T>) {
        (
            (self.min != T::MIN).then_some(self.min),
            (self.max != T::MAX).then_some(self.max),
        )
    }
}

impl<S, T: Number> Argument<S> for NumberArgument<T> {
    type Value<'a> = T;
    type Error = Infallible;

    fn parse(&self, reader: &mut Reader<'_>, _: &S) -> Result<T, SyntaxError<Infallible>> {
        let start = reader.cursor();
        let value = reader.read_number::<T, _>()?;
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

impl<S> Argument<S> for StringArgument {
    type Value<'a> = StringValue<'a>;
    type Error = Infallible;

    fn parse<'a>(
        &self,
        reader: &mut Reader<'a>,
        _: &S,
    ) -> Result<StringValue<'a>, SyntaxError<Infallible>> {
        let string = match self {
            StringArgument::Word => StringSpan {
                span: reader.read_unquoted(),
                quoted: false,
            },
            StringArgument::Phrase => reader.read_string()?,
            StringArgument::Greedy => {
                let start = reader.cursor();
                reader.set_cursor(reader.input().len());
                StringSpan {
                    span: reader.span_from(start),
                    quoted: false,
                }
            }
        };
        Ok(StringValue::new(reader.input(), string))
    }
}
