mod binary_read_guard;
mod budget;
mod error;
mod nbt;
pub mod nbt_read_helper;
pub mod nbt_tag;
mod tag_id;
mod wire;
pub mod write_adaptor;

pub use binary_read_guard::BinaryReadGuard;
pub(crate) use binary_read_guard::reading_binary;
pub use budget::{NbtBudget, NbtQuotaExceeded, with_nbt_budget, without_nbt_budget};
pub use error::{Error, MAX_DEPTH};
pub use nbt::Nbt;
pub use nbt_read_helper::get_nbt_string;
pub use nbt_tag::{
    NBT_ARRAY_TAG, NBT_BYTE_ARRAY_TAG, NBT_INT_ARRAY_TAG, NBT_LONG_ARRAY_TAG, double_identity,
    float_identity, rest_after,
};
pub use tag_id::{
    BYTE_ARRAY_ID, BYTE_ID, COMPOUND_ID, DOUBLE_ID, END_ID, FLOAT_ID, INT_ARRAY_ID, INT_ID,
    LIST_ID, LONG_ARRAY_ID, LONG_ID, SHORT_ID, STRING_ID,
};
pub use wire::{
    WireEntries, WireEntry, WireNbt, WireString, positive_zero_in_place, split_wire,
    split_wire_below, split_wire_payload, split_wire_strings,
};
