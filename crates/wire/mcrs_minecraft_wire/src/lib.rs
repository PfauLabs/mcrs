#![doc = include_str!("../README.md")]
#![no_std]
#![warn(
    trivial_casts,
    trivial_numeric_casts,
    unused_lifetimes,
    unused_import_braces,
    unreachable_pub,
    clippy::dbg_macro
)]

extern crate alloc;
extern crate self as mcrs_minecraft_wire;

#[doc(hidden)]
pub mod __private {
    pub use crate::codec::{read, write};
    pub use crate::{Decode, Encode, ErrorKind, Result, Sink, Site, VarInt};
    #[cfg(feature = "resource")]
    pub use mcrs_minecraft_resource_id::{Resolve, ResolveError};
}

mod bounded;
mod codec;
mod error;
#[cfg(feature = "resource")]
mod from_wire;
mod input;
mod number;
#[cfg(feature = "voxel")]
mod position;
mod reservation;
#[cfg(feature = "resource")]
mod resource_name;
mod sequence;
mod single;
mod sink;
mod string;
mod var_int;
#[cfg(feature = "glam")]
mod vector;

pub use bounded::{Bounded, DecodeWithin, EncodeWithin};
pub use codec::{Decode, Encode, decode_whole};
pub use error::{Error, ErrorKind, Result, Site};
#[cfg(feature = "resource")]
pub use from_wire::{BlockStates, FromWire, WireNames};
pub use input::{MAX_NESTING, decode_count, encode_count};
pub use mcrs_minecraft_wire_macros::{Decode, Encode};
#[cfg(feature = "voxel")]
pub use position::BlockStateNumber;
pub use reservation::reserved_vec;
#[cfg(feature = "resource")]
pub use resource_name::WireId;
pub use sequence::RawBytes;
pub use sink::Sink;
pub use string::{Hex, utf16_byte_offset, utf16_len, utf16_position};
pub use var_int::{VarBytes, VarInt, VarLong, decode_registry_id, encode_registry_id};
