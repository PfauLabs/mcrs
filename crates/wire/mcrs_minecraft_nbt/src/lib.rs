extern crate alloc;

mod big_endian;
mod budget;
mod check;
mod encoded_tag;
mod error;
mod kind;
pub mod nbt_read_helper;
pub mod nbt_tag;
mod number;
mod payload;
mod put;
mod string;
mod view;
mod wire;
mod writer;

pub use big_endian::BigEndian;
pub use budget::{Budget, NbtBudget, NbtQuotaExceeded, with_nbt_budget, without_nbt_budget};
pub use check::Index;
pub use encoded_tag::{EncodedTag, NetworkTag, StringPlace};
pub use error::{Error, MAX_DEPTH, MalformedString, ReadError, WriteError};
pub use kind::{
    BYTE_ARRAY_ID, BYTE_ID, COMPOUND_ID, DOUBLE_ID, END_ID, FLOAT_ID, INT_ARRAY_ID, INT_ID, Kind,
    LIST_ID, LONG_ARRAY_ID, LONG_ID, SHORT_ID, STRING_ID,
};
pub use nbt_read_helper::get_nbt_string;
pub use nbt_tag::{
    NBT_ARRAY_TAG, NBT_BYTE_ARRAY_TAG, NBT_INT_ARRAY_TAG, NBT_LONG_ARRAY_TAG, double_identity,
    float_identity,
};
pub use number::Number;
pub use string::StrRef;
pub use view::{CompoundRef, Entry, ListRef, TagRef, TagView};
pub use wire::{positive_zero_in_place, split_wire, split_wire_below, split_wire_payload};
pub use writer::{Done, Held, LARGEST_NUMBER, ListHead, Writer, is_plain_pair};
