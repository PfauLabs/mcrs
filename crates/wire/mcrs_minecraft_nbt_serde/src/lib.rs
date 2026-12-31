mod array_writer;
mod depth_serializer;
pub mod deserializer;
mod error;
mod fast_reader;
mod fast_skip;
mod flag;
mod key_writer;
mod list;
mod longs;
mod nbt_array;
pub mod nbt_compress;
pub mod serializer;
mod slot;
pub mod tag_deserializer;
pub mod tag_serializer;
mod walk;
mod walk_access;
mod walk_reader;
mod walk_value;
mod whole;
mod wire;
mod wire_bytes;

pub use depth_serializer::depth_of;
pub use deserializer::{from_bytes, from_bytes_unnamed};
pub use error::{Error, WireBytesError};
pub use flag::nbt_flag;
pub use list::{List, ListIter};
pub use longs::{LongVec, Longs};
pub use nbt_array::{
    ArrayKind, ArrayVisitor, nbt_array, nbt_byte_array, nbt_int_array, nbt_long_array,
};
pub use serializer::to_bytes;
pub use slot::Slot;
pub use tag_deserializer::{ArrayAccess, from_compound, from_tag};
pub use tag_serializer::{to_nbt_compound, to_nbt_tag};
pub use walk::{
    DEFAULT_INFLATE_LIMIT, from_file, from_file_in_place, from_file_seed, from_gzip, from_network,
    from_network_in_place, from_network_seed, from_stream,
};
pub use whole::whole;
pub use wire::{WireDeserializer, encode_wire, read_wire};
pub use wire_bytes::encode_wire_bytes;
