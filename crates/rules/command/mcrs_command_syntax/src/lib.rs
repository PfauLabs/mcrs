#![no_std]

extern crate alloc;

mod error;
mod span;
mod suggest;

pub use error::{ErrorKind, LibraryError, SyntaxError};
pub use span::{SEPARATOR, Span, StringSpan};
pub use suggest::{
    Suggestion, SuggestionBuilder, SuggestionList, SuggestionText, recycle, starts_with_ignore_case,
};
