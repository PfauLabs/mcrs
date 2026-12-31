#![doc = include_str!("../README.md")]

mod error;
mod exact;
mod exact_writer;
mod fast_writer;
mod nbt_array;
mod number;
mod probe;
mod read;
mod result_types;
mod single_pass;
mod size_walk;
pub mod tag_deserializer;
mod write;

pub use error::{Error, SerializeError};
pub use nbt_array::{
    ArrayKind, ArrayVisitor, nbt_array, nbt_byte_array, nbt_int_array, nbt_long_array,
};
pub use number::{NumberDeserializer, nbt_flag, whole};
pub use read::{
    DEFAULT_INFLATE_LIMIT, from_file, from_file_in_place, from_file_seed, from_gzip, from_network,
    from_network_in_place, from_network_seed, from_stream,
};
pub use result_types::{List, ListIter, LongVec, Longs, Slot};
pub use tag_deserializer::{from_compound, from_tag};
pub use write::{
    encode_wire, levels_of, overwrite_file, overwrite_network, to_gzip_bytes_vec, to_nbt_compound,
    to_nbt_tag, write_file, write_gzip_compound_tag_to_bytes, write_network,
};
