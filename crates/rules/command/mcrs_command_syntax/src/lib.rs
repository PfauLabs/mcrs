#![no_std]

extern crate alloc;

mod argument;
mod error;
mod number;
mod reader;
mod span;
mod suggest;

pub use argument::{
    Argument, BoolArgument, DoubleArgument, FloatArgument, IntegerArgument, LongArgument,
    NumberArgument, StringArgument,
};
pub use error::{ErrorKind, LibraryError, SyntaxError};
pub use number::Number;
pub use reader::{Reader, StringValue, is_whitespace};
pub use span::{SEPARATOR, Span, StringSpan};
pub use suggest::{
    Suggestion, SuggestionBuilder, SuggestionList, SuggestionText, recycle, starts_with_ignore_case,
};
