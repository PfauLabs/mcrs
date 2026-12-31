mod array_writer;
mod depth_serializer;
mod error;
mod exact;
mod key_writer;
mod nbt_array;
mod number;
mod read;
mod result_types;
pub mod serializer;
mod single_pass;
pub mod tag_deserializer;
pub mod tag_serializer;
mod wire_bytes;

pub use depth_serializer::depth_of;
pub use error::{Error, WireBytesError};
pub use nbt_array::{
    ArrayKind, ArrayVisitor, nbt_array, nbt_byte_array, nbt_int_array, nbt_long_array,
};
pub use number::{NumberDeserializer, nbt_flag, whole};
pub use read::{
    DEFAULT_INFLATE_LIMIT, from_file, from_file_in_place, from_file_seed, from_gzip, from_network,
    from_network_in_place, from_network_seed, from_stream,
};
pub use result_types::{List, ListIter, LongVec, Longs, Slot};
pub use serializer::{to_bytes, to_gzip_bytes_vec, write_gzip_compound_tag_to_bytes};
pub use tag_deserializer::{ArrayAccess, from_compound, from_tag};
pub use tag_serializer::{to_nbt_compound, to_nbt_tag};
pub use wire_bytes::{encode_wire, encode_wire_bytes};
