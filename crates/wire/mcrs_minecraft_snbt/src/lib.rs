#![doc = include_str!("../README.md")]
#![no_std]

extern crate alloc;

mod build;
mod error;
mod java_number;
mod number;
mod parse;
mod reader;
mod text;
mod text_form;
mod write;

pub use error::{IntegerType, SnbtError, SnbtErrorKind};
pub use java_number::{java_double, java_float};
pub use parse::{check_compound, parse_compound, parse_tag, read_compound, read_tag};
pub use text::is_whitespace;
pub use text_form::text_form;
pub use write::{write, write_compound};
