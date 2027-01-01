#![doc = include_str!("../README.md")]
#![no_std]

extern crate alloc;

mod big_endian;
mod budget;
mod check;
mod encoded_tag;
mod error;
mod kind;
mod number;
mod payload;
#[cfg(feature = "serde")]
mod serde;
mod string;
mod tag;
mod view;
mod wire;
mod writer;

pub use big_endian::{BigEndian, IntArray, LongArray};
pub use budget::Budget;
pub use check::{COMPONENT_QUOTA, Index};
pub use encoded_tag::{EncodedTag, NetworkTag, StringPlace};
pub use error::{Error, MAX_DEPTH, MalformedString, ReadError, WriteError};
pub use kind::{
    BYTE_ARRAY_ID, BYTE_ID, COMPOUND_ID, DOUBLE_ID, END_ID, FLOAT_ID, INT_ARRAY_ID, INT_ID, Kind,
    LIST_ID, LONG_ARRAY_ID, LONG_ID, SHORT_ID, STRING_ID,
};
pub use number::{Number, double_identity, float_identity};
#[cfg(feature = "serde")]
pub use serde::{ARRAY_MARKER, BYTE_ARRAY_MARKER, INT_ARRAY_MARKER, LONG_ARRAY_MARKER};
pub use string::{StrRef, TagString, TextRef};
#[cfg(feature = "serde")]
pub use tag::COMPOUND_MARKER;
pub use tag::{Compound, CompoundRef, List, ListRef, Tag, TagRef, unite_repeated_keys};
pub use view::{Compare, CompoundView, Content, Entry, ListView, TagView, same_value};
pub use writer::{Done, Held, LARGEST_NUMBER, ListHead, Writer, is_plain_pair};
