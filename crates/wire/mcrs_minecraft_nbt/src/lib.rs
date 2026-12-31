extern crate alloc;

mod big_endian;
mod budget;
mod check;
mod encoded_tag;
mod error;
mod kind;
mod nbt_tag;
mod number;
mod payload;
mod put;
mod string;
mod view;
mod wire;
mod writer;

pub use big_endian::{BigEndian, IntArray, LongArray};
pub use budget::Budget;
pub use check::Index;
pub use encoded_tag::{EncodedTag, NetworkTag, StringPlace};
pub use error::{Error, MAX_DEPTH, MalformedString, ReadError, WriteError};
pub use kind::{
    BYTE_ARRAY_ID, BYTE_ID, COMPOUND_ID, DOUBLE_ID, END_ID, FLOAT_ID, INT_ARRAY_ID, INT_ID, Kind,
    LIST_ID, LONG_ARRAY_ID, LONG_ID, SHORT_ID, STRING_ID,
};
pub use nbt_tag::{
    CompoundRef, List, ListRef, NBT_ARRAY_TAG, NBT_BYTE_ARRAY_TAG, NBT_INT_ARRAY_TAG,
    NBT_LONG_ARRAY_TAG, NbtCompound, NbtTag, TagRef, deepest, double_identity, float_identity,
    unite_repeated_keys,
};
pub use number::Number;
pub use string::{StrRef, TagString, TextRef};
pub use view::{CompoundView, Content, Entry, ListView, TagView};
pub use writer::{Done, Held, LARGEST_NUMBER, ListHead, Writer, is_plain_pair};
